"""Disposable demo-oem-031 only. Run via run.sh with the contract test environment."""
import base64
import json
from pathlib import Path
import subprocess
import sys
import time
from uuid import uuid4

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "packages/contracts"))
from check_live import check, staff_account

device, bundle = sys.argv[1:]
assert bundle == "local.oem.catalog.parity"


def sim(*args):
    return subprocess.check_output(["xcrun", "simctl", *args], text=True).strip()


def call(method, path, status, token, body=None, business=None, key=None):
    return check(18031, method, "/v1/" + path, status, body, firebase=token,
                 business=business, key=key)[0]


users, tokens = [], {}
for role in ("owner", "admin", "employee"):
    password = uuid4().hex
    email, _, tokens[role] = staff_account(password=password)
    users.append(dict(email=email, password=password, role=role))
owner = tokens["owner"]
business = call("POST", "businesses", 201, owner, dict(name="Cedar Studio"), key=str(uuid4()))["id"]
call("POST", "businesses", 201, owner, dict(name="Empty Studio"), key=str(uuid4()))
product = call("POST", "products", 201, owner, dict(name="Candle", slug="cedar", unit_price_minor=1800),
               business)["id"]
for user in users[1:]:
    role = user["role"]
    code = call("POST", "invitations", 201, owner, dict(email=user["email"], role=role), business)
    call("POST", "invitations/accept", 201, tokens[role], code)

header, payload, _ = owner.split(".")
claims = json.loads(base64.urlsafe_b64decode(payload + "=="))
payload = base64.urlsafe_b64encode(json.dumps(dict(claims, exp=1)).encode()).decode().rstrip("=")
tokens["expired"] = header + "." + payload + "."


def compare(roles):
    cases = []
    for role in roles:
        for change in [dict(name="Client " + role), dict(unit_price_minor=1799)]:
            status = 401 if role == "expired" else 403 if role == "revoked" or (
                role != "owner" and "unit_price_minor" in change) else 200
            expected = {401: "UNAUTHORIZED", 403: "FORBIDDEN", 200: "OK"}[status]
            body = call("PATCH", "products/" + product, status, tokens[role], change, business)
            if status != 200:
                assert body["code"] == expected
            cases.append(dict(token=tokens[role], role=role, input=change, expected=expected))
    subprocess.run(["node", "web-parity.mjs"], check=True, text=True,
                   input=json.dumps(dict(cases=cases, product=product, business=business)))


compare(list(tokens))
folder = Path(sim("get_app_container", device, bundle, "data")) / "Documents"
fixture, result, marker = [folder / name for name in ("fixture.json", "result", "revoked")]


def wait(expected):
    for _ in range(300):
        state = result.read_text() if result.exists() else ""
        if state == expected:
            return
        if state.startswith("failed"):
            raise RuntimeError(state)
        time.sleep(.1)
    raise RuntimeError("Simulator timed out waiting for " + expected)


try:
    for file in [fixture, result, marker]:
        file.unlink(missing_ok=True)
    fixture.write_text(json.dumps(dict(users=users, business=business, product=product, expired=tokens["expired"])))
    sim("launch", "--terminate-running-process", device, bundle)
    wait("ready")
    time.sleep(1)
    sim("io", device, "screenshot", "/private/tmp/oem035-editor.png")
    members = call("GET", "memberships", 200, owner, business=business)
    employee = next(m for m in members if m["role"] == "employee")
    call("DELETE", "memberships/" + employee["id"], 200, owner, business=business)
    marker.touch()
    wait("passed")
    tokens["revoked"] = tokens["employee"]
    compare(["revoked"])
    saved = call("GET", "products", 200, owner, business=business)[0]
    assert saved["name"] == "Cedar candle · employee" and saved["unit_price_minor"] == 1850
    print("Owner, admin, employee, revoked and expired passed on simulator, web client and API")
finally:
    for file in [fixture, result, marker]:
        file.unlink(missing_ok=True)
