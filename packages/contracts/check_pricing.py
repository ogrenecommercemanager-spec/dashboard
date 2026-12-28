"""Synthetic accounts only. Requires check_connect --lab and its disposable offline DB."""
from concurrent.futures import ThreadPoolExecutor
from datetime import datetime, timedelta
from uuid import UUID, uuid4
import subprocess
import os
import sys
from pathlib import Path
from check_live import check, staff_account

PORT = 18042
PATH = "/v1/pricing"


def sql(statement):
    return subprocess.check_output([
        "docker", "exec", "oem041-live", "psql", "-Atq", "-v", "ON_ERROR_STOP=1",
        "-U", "postgres", "-d", "oem041offline", "-c", statement], text=True).strip()


def main():
    if not __debug__:
        raise RuntimeError("Assertions required")
    password = uuid4().hex
    email, _, owner = staff_account(password=password)
    reviewer, _, operator = staff_account(password=password)
    outsider = staff_account()[2]
    def identify(token):
        return UUID(check(PORT, "GET", "/v1/me", 200, firebase=token, business=None)[0]["id"])

    identify(owner)
    identify(outsider)
    actor = identify(operator)
    store = UUID(check(PORT, "POST", "/v1/businesses", 201, dict(name="Terms demo"),
                       key=str(uuid4()), firebase=owner, business=None)[0]["id"])

    def call(token, status=200, **body):
        return check(PORT, "POST" if body else "GET", PATH, status, body or None,
                     firebase=token, business=str(store))[0]

    def act(token, rev, action, plan, status=200, **extra):
        return call(token, status, revision=rev, action=action, plan=plan, **extra)

    def billing(token, status=200):
        return check(PORT, "POST", "/v1/billing/setup", status, firebase=token, business=str(store))[0]

    assert billing(owner)["state"] == "not_required"
    call(operator, 403)
    act(owner, 0, "request", "sales", 409)
    act(owner, 0, "request", "monthly", 400, side="operator")
    assert act(owner, 0, "request", "monthly")["active"] == ""
    act(owner, 1, "accept", "monthly", 409)
    sql(f"INSERT INTO pricing_access VALUES ('{store}','{actor}',true)")
    billing(operator, 403)
    billing(outsider, 403)
    call(outsider, 403)
    act(outsider, 1, "accept", "monthly", 403)
    assert act(operator, 1, "counter", "sales")["pending"] == "sales"
    act(operator, 1, "accept", "monthly", 409)
    act(owner, 2, "accept", "monthly", 409)
    sql(f"UPDATE pricing_access SET commerce=false WHERE business_id='{store}'")
    act(owner, 2, "accept", "sales", 409)
    act(owner, 2, "decline", "sales")
    sql(f"UPDATE pricing_access SET commerce=true WHERE business_id='{store}'")
    act(owner, 3, "request", "monthly")

    def approve(_):
        try:
            act(operator, 4, "accept", "monthly")
            return 200
        except AssertionError as exc:
            if exc.args != (("POST", PATH, 200, 409),):
                raise
            return 409

    with ThreadPoolExecutor(2) as pool:
        assert sorted(pool.map(approve, range(2))) == [200, 409]
    assert act(owner, 5, "request", "sales")["active"] == "monthly"
    assert act(operator, 6, "decline", "sales")["active"] == "monthly"
    act(owner, 7, "request", "sales")
    assert act(operator, 8, "counter", "hybrid")["active"] == "monthly"
    assert act(owner, 9, "accept", "hybrid")["active"] == "hybrid"
    assert sql(f"SELECT count(*),count(distinct actor_id),count(distinct request_id) FROM pricing_events WHERE business_id='{store}'") == "10|2|10"
    print("Pricing review passed including race, eligibility loss and audit")
    def extend(token, status, revision=1, days=7):
        return check(PORT, "POST", "/v1/trial/extensions", status,
                     dict(revision=revision, days=days), firebase=token, business=str(store))[0]

    def publish(event):
        fixture = Path(__file__).resolve().parents[2] / "api/local/publish_trial.sql"
        subprocess.run(["docker", "exec", "-i", "oem041-live", "psql", "-q", "-v", "ON_ERROR_STOP=1",
                        "-U", "postgres", "-d", "oem041offline", "-v", f"business={store}",
                        "-v", f"event={event}"], input=fixture.read_bytes(), check=True)

    assert call(owner)["trial_revision"] == 0
    extend(operator, 409)
    launch = uuid4()
    publish(launch)
    first = call(owner)
    assert first["trial_active"] and first["trial_revision"] == 1
    assert sql(f"SELECT ends_at-recorded_at=interval '1440 hours' FROM trial_events WHERE business_id='{store}'") == "t"
    publish(launch)
    publish(uuid4())
    assert call(owner) == first
    extend(owner, 403)
    extend(outsider, 403)
    extend(operator, 400, days=0)
    result = extend(operator, 200)
    extend(operator, 409)
    publish(uuid4())
    assert call(owner)["trial_end"] == result["end"]
    assert datetime.fromisoformat(result["end"].replace("Z", "+00:00")) - datetime.fromisoformat(
        first["trial_end"].replace("Z", "+00:00")) == timedelta(days=7)
    print("Trial launch, republish, access and extension replay checks passed")
    if sys.argv[1:] == ["--browser"]:
        subprocess.run(["node_modules/.bin/playwright", "test", "pricing.spec.ts", "--workers=1"],
                       cwd=Path(__file__).resolve().parents[2] / "apps/dashboard", check=True,
                       env=dict(os.environ, PLAYWRIGHT_BASE_URL="http://127.0.0.1:15142",
                                TERMS_STORE=str(store), TERMS_OWNER=email, TERMS_REVIEWER=reviewer,
                                TERMS_PASSWORD=password))
        assert billing(owner)["state"] == "not_required"
        assert sql(f"SELECT count(*) FROM billing_setup WHERE business_id='{store}' AND method_id IS NOT NULL") == "1"


    version=call(owner)['revision']
    active=call(owner)['active']
    act(owner,version,'request','monthly',400,effective_at='2099-01-01')
    act(owner,version,'request','promo',409)
    act(owner,version,'request','monthly')
    assert act(operator,version+1,'counter','promo')['active']==active
    assert act(owner,version+2,'accept','promo')['promo_end']
    assert sql(f"SELECT bps FROM effective_terms('{store}')")=='5'
    sql(f"UPDATE pricing_events SET created_at=now()-interval '31 days' WHERE business_id='{store}' AND variant='promo'")
    assert sql(f"SELECT bps FROM effective_terms('{store}')")=='10'
    act(owner,version+3,'request','info')
    assert act(operator,version+4,'accept','info')['active']=='info'
    act(owner,version+5,'request','cancelled')
    assert act(operator,version+6,'accept','cancelled')['active']=='cancelled'
    act(owner,version+7,'request','monthly',409)
    assert sql(f"SELECT count(*) FROM trial_events WHERE business_id='{store}'")!='0'
    print('Verified negotiated discount, expiry, grandfathering, commerce off and cancellation')

if __name__ == "__main__":
    main()
