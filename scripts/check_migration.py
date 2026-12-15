"""TB-02.5. Build both pinned APIs and exercise one disposable PostgreSQL 17 cluster."""
import json
import subprocess
import time
import uuid
from concurrent.futures import ThreadPoolExecutor
from contextlib import ExitStack, contextmanager
from http.client import HTTPConnection
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
OLD = "25bf4ada893ea102d40111e5dddb942c9aea6141"
NEW = "71d690ee061ea36e02692ebdfd3ff686e7f95bad"
NET = "tb025-" + uuid.uuid4().hex[:12]
ADMIN = "postgres://postgres:disposable@db/postgres"
RUNTIME = "postgres://platform_runtime:local_runtime_only@db/postgres"
STORE = "10000000-0000-4000-8000-000000000001"
CATALOG = "/v1/products"


def run(*args, data=None):
    return subprocess.check_output(args, cwd=ROOT, input=data).decode().strip()


def image(revision):
    archive = subprocess.check_output(["git", "archive", revision + ":api"], cwd=ROOT)
    result = run("docker", "build", "--quiet", "-", data=archive).splitlines()[-1]
    print("Built", revision[:7], result, flush=True)
    return result


@contextmanager
def container(*args):
    cid = run("docker", "run", "--detach", "--network", NET, *args)
    try:
        yield cid
    except Exception:
        subprocess.run(["docker", "logs", "--tail", "20", cid], check=False)
        raise
    finally:
        run("docker", "rm", "--force", "--volumes", cid)


def sql(db, statement):
    return run("docker", "exec", "-i", db, "psql", "-XAtq", "-v", "ON_ERROR_STOP=1",
               "-U", "postgres", data=statement.encode())


def migrate(db, build, revision):
    run("docker", "run", "--rm", "--network", NET, "-e", "DATABASE_URL=" + ADMIN,
        build, "platform-api", "migrate")
    for script in ("runtime", "fixtures"):
        sql(db, run("git", "show", f"{revision}:api/local/{script}.sql"))


def request(port, path=CATALOG, method="GET", body=None, status=200, key=None):
    headers = {"Authorization": "Bearer fixture-a", "X-Business-Id": STORE,
               "Content-Type": "application/json"}
    if key:
        headers["Idempotency-Key"] = key
    conn = HTTPConnection("127.0.0.1", port, timeout=5)
    try:
        conn.request(method, path, json.dumps(body) if body is not None else None, headers)
        response = conn.getresponse()
        raw = response.read()
        assert response.status == status, (method, path, response.status, raw)
        return json.loads(raw) if raw else None
    finally:
        conn.close()


@contextmanager
def api(build):
    with container("-e", "APP_ENV=local", "-e", "DATABASE_URL=" + RUNTIME,
                   "-p", "127.0.0.1::8080", build) as cid:
        port = int(run("docker", "port", cid, "8080/tcp").rsplit(":", 1)[1])
        for _ in range(60):
            try:
                request(port, "/readyz")
                break
            except OSError:
                time.sleep(0.25)
        else:
            raise TimeoutError("API startup")
        yield port


def history(db):
    return sql(db, "SELECT version, success, encode(checksum,'hex') FROM _sqlx_migrations ORDER BY version;").splitlines()


def check(db, previous, current):
    migrate(db, previous, OLD)
    before = history(db)
    assert len(before) == 4 and all("|t|" in row for row in before)
    with api(previous) as old:
        original = request(old, CATALOG, "POST", {"name": "Legacy", "slug": "legacy"}, 201)
        baseline = request(old)
        assert original in baseline and len(baseline) == 2
        item = CATALOG + "/" + original["id"]
        # Keep a warmed API and its SQLx pool alive throughout the rollout.
        with ThreadPoolExecutor(max_workers=1) as worker:
            job = worker.submit(migrate, db, current, NEW)
            reads = 0
            while not job.done():
                assert request(old) == baseline
                reads += 1
                time.sleep(0.05)
            job.result()
        after = history(db)
        assert after[:-1] == before and after[-1].startswith("202612150004|t|")
        assert reads > 0 and request(old) == baseline
        print(f"Upgrade passed with {reads} old API reads in the rollout window")
        edited = request(old, item, "PATCH", {"name": "From old"})
        assert edited["name"] == "From old"
        with api(current) as new:
            assert edited in request(new)
            added = request(new, CATALOG, "POST", {"name": "New", "slug": "new"}, 201)
            assert added in request(old)
            updated = request(new, item, "PATCH", {"slug": "renamed"})
            assert updated == {**edited, "slug": "renamed"} and updated in request(old)
            cedar = next(p for p in baseline if p["slug"] == "cedar-candle")
            key = str(uuid.uuid4())
            draft = {"items": [{"product_id": cedar["id"], "quantity": 2}]}
            order = request(new, "/v1/orders", "POST", draft, 201, key)
            assert order["items"][0]["unit_price_minor"] == 1800
            request(old, "/v1/orders", "POST", draft, 404, key)
            changed = request(old, CATALOG + "/" + cedar["id"], "PATCH", {"name": "Updated"})
            assert changed in request(new)
            assert request(new, "/v1/orders", "POST", draft, 201, key) == order
            assert request(old) == request(new)
            print("Both versions passed shared catalog reads, writes and snapshot replay")

        # Simulate reverting application traffic without undoing any SQL.
        request(old, "/readyz")
        saved = request(old, CATALOG, "POST", {"name": "Rollback", "slug": "rollback"}, 201)
        expected = request(old)
        assert saved in expected and len(expected) == 4

    with api(previous) as restarted:
        assert request(restarted) == expected
    migrate(db, current, NEW)
    assert history(db) == after
    with api(current) as restored:
        assert request(restored) == expected
        assert request(restored, "/v1/orders", "POST", draft, 201, key) == order
    assert sql(db, """SELECT (SELECT count(*) FROM audit_events), (SELECT count(*) FROM orders),
                   (SELECT count(*) FROM order_items), (SELECT count(*) FROM outbox_events);""") == "6|1|1|1"
    print("Rollback, cold restart and re-upgrade passed. 6 audit events, 1 draft, 1 line, 1 event.")


def main():
    if not __debug__:
        raise RuntimeError("Assertions required. Run without Python optimization.")
    previous, current = image(OLD), image(NEW)
    assert previous != current
    with ExitStack() as stack:
        run("docker", "network", "create", NET)
        stack.callback(run, "docker", "network", "rm", NET)
        db = stack.enter_context(container("--network-alias", "db", "-e",
                                           "POSTGRES_PASSWORD=disposable", "postgres:17"))
        for _ in range(60):
            try:
                run("docker", "exec", db, "pg_isready", "-h", "127.0.0.1", "-U", "postgres")
                break
            except subprocess.CalledProcessError:
                time.sleep(0.5)
        else:
            raise TimeoutError("PostgreSQL startup")
        check(db, previous, current)


if __name__ == "__main__":
    main()
