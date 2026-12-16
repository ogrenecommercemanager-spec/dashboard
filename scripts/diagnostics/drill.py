"""Synthetic local exercise. Requires oem031-tests, Auth emulator and the contract test venv."""
from concurrent.futures import ThreadPoolExecutor
from contextlib import ExitStack
from http.client import HTTPConnection
from pathlib import Path
from uuid import UUID, uuid4
from math import ceil
import base64
import json
import os
import subprocess as sp
import sys
import time

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "packages/contracts"))
from check_live import staff_account

API = ROOT / "api/target/debug/platform-api"
DOCKER = ["docker", "exec", "-i", "oem031-tests"]
DB = "drill_" + uuid4().hex[:10]
RELEASE = DB.replace("_", "-")
URL = "@127.0.0.1:19431/" + DB
OPS = Path(sys.argv[1])
CANARY = "PRIVATE-CANARY-" + uuid4().hex


def sql(statement, db=DB):
    return sp.check_output(DOCKER + ["psql", "-XAtq", "-U", "postgres", "-d", db,
                                    "-v", "ON_ERROR_STOP=1"], input=statement, text=True).strip()


def call(port, method, path, status, token=None, business=None, body=None, key=None):
    headers = {"Content-Type": "application/json", "X-Request-ID": CANARY}
    if token:
        headers["Authorization"] = "Bearer " + token
    if business:
        headers["X-Business-ID"] = business
    if key:
        headers["Idempotency-Key"] = key
    conn = HTTPConnection("127.0.0.1", port, timeout=10)
    start = time.perf_counter()
    try:
        conn.request(method, path, json.dumps(body) if body else None, headers)
        res = conn.getresponse()
        data = res.read()
        elapsed = (time.perf_counter()-start)*1000
        assert res.status == status, (method, status, res.status)
        return json.loads(data) if data.startswith((b"[", b"{")) else None, str(UUID(res.headers["X-Request-ID"])), elapsed
    finally:
        conn.close()


def percentiles(samples):
    return [round(sorted(samples)[ceil(p*len(samples)/100)-1], 2) for p in (50, 95, 99)]


def start(stack, port, output):
    log = stack.enter_context((OPS / f"{RELEASE}-{port}.log").open("xb"))
    env = dict(os.environ, DATABASE_URL="postgres://platform_runtime:local_runtime_only"+URL,
               PORT=str(port), APP_ENV="local", OEM_FIREBASE_PROJECT="demo-oem-031",
               OEM_RELEASE=RELEASE, RUST_LOG="info")
    env.pop("OEM_DIAGNOSTICS_SOCKET", None)
    if output:
        env["OEM_DIAGNOSTICS_SOCKET"] = str(output)
    proc = sp.Popen([API], env=env, stdout=log, stderr=log)
    def stop():
        proc.terminate()
        proc.wait(timeout=5)
    stack.callback(stop)
    for _ in range(100):
        time.sleep(.05)
        assert proc.poll() is None, "test API did not start"
        try:
            call(port, "GET", "/healthz", 200)
            return
        except ConnectionRefusedError:
            pass
    raise TimeoutError


def exercise():
    assert (OPS/"events.sock").is_socket() and not OPS.stat().st_mode & 0o077
    assert "127.0.0.1:19431" in sp.check_output(["docker","port","oem031-tests","5432/tcp"],text=True)
    sp.run(DOCKER + ["createdb", "-U", "postgres", DB], check=True)
    sp.run([API, "migrate"], env=dict(os.environ, DATABASE_URL="postgres://postgres:disposable"+URL),
           check=True, stdout=sp.DEVNULL)
    sql((ROOT/"api/local/runtime.sql").read_text())
    email, _, owner = staff_account()
    _, _, outsider = staff_account()
    with ExitStack() as stack:
        start(stack, 18038, OPS/"events.sock")
        start(stack, 18039, None)
        start(stack, 18040, OPS/"absent.sock")
        port = 18038
        biz = call(port,"POST","/v1/businesses",201,owner,body={"name":"Diagnostics demo"},key=str(uuid4()))[0]["id"]
        def get(p):
            return call(p,"GET","/v1/products",200,owner,biz)[2]
        get(18040)
        denied = call(port,"GET","/v1/products",403,outsider,biz)[1]
        header, payload, _ = owner.split(".")
        claims = json.loads(base64.urlsafe_b64decode(payload+"=="))
        expired = base64.urlsafe_b64encode(json.dumps(dict(claims,exp=1)).encode()).decode().rstrip("=")
        call(port,"GET","/v1/me",401,header+"."+expired+".")
        call(port,"GET","/v1/missing/"+CANARY+"?debug="+CANARY,404)
        samples = {18038:[], 18039:[]}
        with ThreadPoolExecutor(4) as pool:
            for p in samples:
                list(pool.map(get,[p]*8))
            for p in (18039,18038,18038,18039):
                samples[p].extend(pool.map(get,[p]*40))
        for p,values in samples.items():
            print(p,"80 GET requests, concurrency 4, p50/95/99 ms",percentiles(values),flush=True)
        def save(slug, status=201):
            return call(port,"POST","/v1/products",status,owner,biz,
                        dict(name=CANARY,slug=slug,unit_price_minor=1299))
        product = save("base")[0]["id"]
        key = str(uuid4())
        retries = [call(port,"POST","/v1/orders",201,owner,biz,
                        dict(items=[dict(product_id=product,quantity=1)]),key)[1] for _ in range(2)]
        assert retries[0]!=retries[1]
        # A missing audit permission must roll back the entire transaction.
        sql("REVOKE INSERT(product_id) ON audit_events FROM platform_runtime")
        failures = [save("fault-"+str(i),500)[1] for i in range(4)]
        sql("GRANT INSERT(product_id) ON audit_events TO platform_runtime")
        assert sql("SELECT count(*) FROM products WHERE slug LIKE 'fault-%'")=="0"
        assert sql("SELECT count(*) FROM audit_events WHERE request_id IN ("+
                   ",".join("'"+str(UUID(i))+"'" for i in failures)+")")=="0"
        sql("""CREATE FUNCTION demo_delay() RETURNS trigger LANGUAGE plpgsql AS $$
        BEGIN PERFORM pg_sleep(0.45); RETURN NEW; END $$;
        CREATE TRIGGER delay_test BEFORE INSERT ON products FOR EACH ROW
        WHEN (NEW.slug LIKE 'slow-%') EXECUTE FUNCTION demo_delay();""")
        with ThreadPoolExecutor(10) as pool:
            slow = list(pool.map(save,["slow-"+str(i) for i in range(10)]))
        for i in range(4):
            save("healthy-"+str(i))
        time.sleep(2)
    raw = (OPS/"snapshot.js").read_text()
    logs = "".join(f.read_text() for f in OPS.glob(RELEASE+"-*.log"))
    assert biz not in logs and "Diagnostics demo" not in logs
    assert all(secret not in raw + logs for secret in (owner, outsider, email, CANARY, key, product))
    state = json.loads(raw[len("window.receive("):-2])
    events = {e["id"]:e for e in state["events"] if e["release"]==RELEASE}
    assert not events[denied]["business_id"] and not events[denied]["business_name"]
    assert events[failures[0]]["business_id"] == biz and events[failures[0]]["business_name"] == "Diagnostics demo"
    assert events[denied]["tenant"] is None and events[denied]["outcome"]=="denied"
    assert len({events[i]["retry"] for i in retries})==1 and events[retries[0]]["retry"]
    assert all(events[i]["stage"]=="audit" for i in failures)
    assert len({events[i]["tenant"] for i in failures})==1
    print("Slow writes transaction / wait p50/95/99 ms",
          *[percentiles([events[i]["parts"][k]/1000 for _,i,_ in slow]) for k in ("transaction","pool")])
    alerts = [a for a in state["alerts"] if a["release"]==RELEASE]
    print(RELEASE,[(a["kind"],a["count"],bool(a["recovered"])) for a in alerts],flush=True)
    assert len(alerts)==3 and all(a["recovered"] for a in alerts)
    assert next(a for a in alerts if a["kind"]=="Server errors")["count"]==4
    assert "diagnostics sink unavailable" in (OPS/f"{RELEASE}-18040.log").read_text()
    # Rebuild into a new database without replacing any previous data.
    backup = sp.check_output(DOCKER+["pg_dump","-U","postgres","-Fc",DB])
    restored = DB+"_restore"
    sp.run(DOCKER+["createdb","-U","postgres",restored],check=True)
    sp.run(DOCKER+["pg_restore","-U","postgres","--exit-on-error","-d",restored],input=backup,check=True)
    for table in ("audit_events","products","orders","order_items","outbox_events","memberships"):
        query = f"SELECT md5(string_agg(row_to_json(t)::text,',' ORDER BY id)) FROM {table} t"
        assert sql(query)==sql(query,restored)
    print("Restore verified",DB,restored,"events",len(events),"dropped",state["dropped"],"invalid",state["invalid"])


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("Assertions required")
    os.umask(0o077)
    exercise()
