"""Run a private, simulated Stripe CLI against an isolated owner API and disposable DB."""
from concurrent.futures import ThreadPoolExecutor
from http.client import HTTPConnection
import hashlib
import hmac
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time
from uuid import uuid4

from check_live import check, staff_account

PORT = 18042
SECRET = os.urandom(32).hex()
CHECKOUT_SECRET = os.urandom(32).hex()
BILLING_SECRET = os.urandom(32).hex()
WEBHOOK = "/v1/payments/webhooks"
LINK = "/v1/stripe/onboarding-link"
STATUS = "/v1/stripe/status"

# Executed only by the isolated process below. No network, credentials or Stripe SDK.
FAKE = """#!/usr/bin/env python3
import json, sys
from pathlib import Path
store = Path(sys.argv[2])
# Simulate Checkout setup without contacting Stripe. First retrieval represents
# successful completion. Only the isolated temporary fixture sees these IDs.
verb, path = sys.argv[3:5]
params = dict(x.split("=",1) for x in sys.argv[5:] if "=" in x)
if verb=='get' and path.startswith(('/v1/disputes/','/v1/payouts/')):
    owner,resource=json.loads(store.with_name(path.split('/')[-1]).read_text())
    assert sys.argv[sys.argv.index('--stripe-account')+1]==owner
    print(json.dumps(resource))
    sys.exit()
if verb=='get' and path=='/v1/invoices':
    rows=[json.loads(f.read_text())[1] for f in store.parent.glob('in_*')]
    print(json.dumps(dict(object='list',has_more=False,data=[v for v in rows if v['customer']==params['customer'] and v['status']=='paid'])))
    sys.exit()
if verb=='get' and path=='/v1/balance':
    print(json.dumps(dict(object='balance',livemode=False)))
    sys.exit()
if verb=='post' and path=='/v1/transfers':
    key=sys.argv[sys.argv.index('-i')+1]
    assert '--stripe-account' not in sys.argv and params['currency']=='usd'
    ref=store.with_name(key)
    if not ref.exists():
        ref.write_text(json.dumps(dict(livemode=False,object='transfer',id='tr_'+key.replace('-',''),
           amount=int(params['amount']),destination=params['destination'],currency='usd',reversed=False,
           amount_reversed=0,metadata=dict(oem_request=params['metadata[oem_request]']))))
        sys.exit(1)
    print(ref.read_text())
    sys.exit()
if path.startswith(('/v1/payment_intents/','/v1/application_fees/')) or (verb=='post' and path=='/v1/refunds'):
    fixture=store.with_name('refund-state')
    state=json.loads(fixture.read_text())
    if path.startswith('/v1/application_fees/'):
        assert '--stripe-account' not in sys.argv and path.split('/')[3]=='fee_fake'
    else:
        assert sys.argv[sys.argv.index('--stripe-account')+1]==state['account']
    if verb=='get':
        if path.startswith('/v1/payment_intents/'):
            assert path.endswith(state['intent'])
            out=dict(id=state['intent'],livemode=False,latest_charge=dict(payment_intent=state['intent'],
                application_fee='fee_fake',id='ch_fake',amount_captured=11500,amount_refunded=state['returned']))
        else:
            out=dict(id='fee_fake',account=state['account'],charge='ch_fake',currency='usd',amount=10,
                     amount_refunded=state['credited'],livemode=False)
    else:
        key=sys.argv[sys.argv.index('-i')+1]
        n=int(params['amount'])
        buyer=path=='/v1/refunds'
        if key not in state:
            if buyer:
                assert params['payment_intent']==state['intent']
                state['returned']+=n
                assert state['returned']<=11500
                state[key]=dict(object='refund',id='re_'+state['intent'][3:]+str(state['returned']),payment_intent=state['intent'],status='succeeded')
            else:
                state['credited']+=n
                assert state['credited']<=10
                state[key]=dict(object='fee_refund',id='fr_'+state['intent'][3:]+str(state['credited']),fee='fee_fake')
            state[key].update(amount=n,currency='usd')
            fixture.write_text(json.dumps(state))
            if not buyer and state['returned']==5750:
                sys.exit(1)
        out=state[key]
    print(json.dumps(out))
    sys.exit()
price=dict(object="price",id="price_monthly",active=True,livemode=False,currency="usd",
           unit_amount=1000,billing_scheme="per_unit",recurring=dict(interval="month",interval_count=1,usage_type="licensed"))
if verb=="get" and path=="/v1/prices/price_monthly":
    print(json.dumps(price))
    sys.exit()
if verb=="get" and path.startswith("/v1/subscriptions/"):
    v=json.loads(store.with_name(path.split("/")[-1]).read_text())
    print(json.dumps(v))
    sys.exit()
if verb=="post" and path=="/v1/subscriptions":
    assert params["items[0][price]"]==price["id"] and params["collection_method"]=="charge_automatically"
    assert params["default_payment_method"]=="pm_"+params["customer"][4:]
    key=sys.argv[sys.argv.index("-i")+1]
    ref=store.with_name(key)
    sub=dict(object="subscription",id="sub_"+key.replace("-",""),customer=params["customer"],
             status="trialing",trial_end=int(params["trial_end"]),livemode=False,
             default_payment_method=params["default_payment_method"],items=dict(data=[dict(price=price,quantity=1)]))
    if ref.exists():
        assert json.loads(ref.read_text())==sub
    else:
        ref.write_text(json.dumps(sub))
    failure=store.with_name("lost-response")
    if failure.exists():
        failure.unlink()
        sys.exit(1)
    print(json.dumps(sub))
    sys.exit()
if verb=="get" and path=="/v1/refunds":
    account,charge,page=json.loads(store.with_name(params["starting_after"]).read_text())
    assert account==sys.argv[sys.argv.index("--stripe-account")+1] and charge==params["charge"]
    print(json.dumps(page))
    sys.exit()
if verb=="get" and path.startswith(("/v1/charges/","/v1/invoices/")):
    owner,obj=json.loads(store.with_name(path.split("/")[-1]).read_text())
    if path.startswith("/v1/charges/"):
        assert owner==sys.argv[sys.argv.index("--stripe-account")+1]
        assert sys.argv[-2:]==["-e","refunds"]
    else:
        assert "--stripe-account" not in sys.argv
    print(json.dumps(obj))
    sys.exit()
if "--stripe-account" in sys.argv and path.startswith("/v1/checkout/sessions"):
    account=sys.argv[sys.argv.index("--stripe-account")+1]
    if path.endswith('/expire'):
        ref=store.with_name(path.split('/')[-2])
        owner,obj,meta=json.loads(ref.read_text())
        assert owner==account and obj['status']=='open'
        obj.update(status='expired',payment_status='unpaid',url=None)
        ref.write_text(json.dumps([account,obj,meta]))
    elif verb=="post":
        assert params["mode"]=="payment" and params["allowed_payment_method_types[]"]=="card"
        order=params["client_reference_id"]
        ref="cs_test_"+order.replace("-","")
        total=sum(int(v) for k,v in params.items() if k.endswith("[unit_amount]"))
        obj=dict(livemode=False,id=ref,object="checkout.session",mode="payment",status="open",
                 client_reference_id=order,amount_total=total,currency="usd",url="https://checkout.stripe.com/c/pay/"+ref)
        if not store.with_name(ref).exists():
            store.with_name(ref).write_text(json.dumps([account,obj,params]))
            if store.with_name('drop-order').exists():
                store.with_name('drop-order').unlink()
                sys.exit(1)
        else:
            owner,obj,original=json.loads(store.with_name(ref).read_text())
            assert original==params and owner==account
    else:
        owner,obj,_=json.loads(store.with_name(path.split("/")[-1]).read_text())
        assert account==owner
    print(json.dumps(obj))
    sys.exit()
if verb == "post" and path == "/v1/customers":
    owner = params["metadata[business_id]"]
    print(json.dumps(dict(livemode=False, object="customer", id="cus_"+owner.replace("-",""),
                          metadata=dict(business_id=owner))))
    sys.exit()
if verb == "post" and path == "/v1/checkout/sessions":
    assert params["mode"] == "setup" and params["allowed_payment_method_types[]"] == "card"
    assert params["customer"] == "cus_"+params["client_reference_id"].replace("-","")
    ref = "cs_test_"+params["customer"][4:]+("renew" if sys.argv[sys.argv.index("-i")+1].startswith("renew-") else "")
    obj = dict(livemode=False,object="checkout.session",id=ref,customer=params["customer"],
               client_reference_id=params["client_reference_id"],mode="setup",status="open",
               url="https://checkout.stripe.com/c/pay/"+ref)
    store.with_name(ref).write_text(json.dumps(obj))
    if store.with_name("drop-setup").exists():
        store.with_name("drop-setup").unlink()
        sys.exit(1)
    print(json.dumps(obj))
    sys.exit()
if verb == "get" and path.startswith("/v1/checkout/sessions/"):
    assert sys.argv[5:]==["-e","setup_intent.payment_method"]
    obj=json.loads(store.with_name(path.split("/")[-1]).read_text())
    if store.with_name("expire-setup").exists():
        store.with_name("expire-setup").unlink()
        print(json.dumps(dict(obj,status="expired",url=None)))
        sys.exit()
    customer=obj["customer"]
    method=dict(object="payment_method",livemode=False,type="card",customer=customer,id="pm_"+customer[4:])
    obj.update(status="complete",url=None,setup_intent=dict(object="setup_intent",customer=customer,
               status="succeeded",livemode=False,payment_method=method))
    print(json.dumps(obj))
    sys.exit()
args = sys.argv[5:]
if args[:2] == ['accounts', 'create']:
    account = 'acct_' + args[-1].replace('-', '')
    print(json.dumps(dict(livemode=False, object='v2.core.account', id=account)))
elif args[:2] == ['account_links','create']:
    data = json.loads(args[-1])
    print(json.dumps(dict(livemode=False, account=data['account'], object='v2.core.account_link',
                          url='https://connect.stripe.com/fixture')))
elif args[:2] == ['accounts','retrieve']:
    scoped = store.with_name(args[2])
    status = (scoped if scoped.exists() else store).read_text()
    if status == 'outage':
        sys.exit(1)
    requirements = dict(entries=[])
    if status == 'warning':
        status = 'active'
        due = dict(status='currently_due')
        requirements = dict(entries=[dict(description='identity.business_details.documents.bank_account_ownership_verification',
            impact=dict(restricts_payouts=dict(deadline=due)))],
            summary=dict(minimum_deadline=dict(status='currently_due',time='2027-01-05T05:36:21.000Z')))
    cards, payouts = {"card": ("restricted","active"), "payout": ("active","restricted")}.get(status, (status,status))
    caps = dict(card_payments=dict(status=cards),stripe_balance=dict(payouts=dict(status=payouts)))
    print(json.dumps(dict(livemode=False, object='v2.core.account', closed=False, id=args[2], requirements=requirements,
                          configuration=dict(merchant=dict(capabilities=caps)))))
else:
    sys.exit(1)
"""

def deliver(account, event, expected=200, corrupt=False, legacy=False):
    body = json.dumps(dict(id=event, object="v2.core.event", type="v2.core.account.updated",
                           livemode=False, related_object=dict(id=account, type="v2.core.account"))).encode()
    if legacy:
        body = json.dumps(dict(id=event, object="v2.core.event", type="v1.account.updated",
                               context=account, livemode=False, related_object=dict(id=account, type="account"))).encode()
    now = str(int(time.time()))
    signature = hmac.new(SECRET.encode(), now.encode()+b"."+body, hashlib.sha256).hexdigest()
    conn = HTTPConnection("127.0.0.1", PORT, timeout=15)
    conn.request("POST", WEBHOOK, body + (b" " if corrupt else b""),
                 {"Stripe-Signature": f"t={now},v1={signature}"})
    response = conn.getresponse()
    assert response.status == expected, (response.status, expected)
    response.read()
    conn.close()

def run(store):
    token = staff_account()[2]
    def business():
        result, _ = check(PORT, "POST", "/v1/businesses", 201, dict(name="Sample"),
                          firebase=token, business=None, key=str(uuid4()))
        return dict(firebase=token,business=result["id"])
    a, b = business(), business()
    def assert_state(caller, status):
        assert check(PORT, "GET", STATUS, 200, **caller)[0] == dict(status=status,payment_ready=status=="ready")
    assert_state(a,"disconnected")
    for _ in range(2):
        assert check(PORT, "POST", LINK, 200, **a)[0]["url"].endswith("/fixture")
    assert_state(a,"pending")
    account = "acct_oemsandbox" + a["business"].replace("-", "")
    key = "evt_" + uuid4().hex
    store.write_text("active")
    deliver(account, key, 401, corrupt=True)
    deliver("acct_unknown",key)
    assert_state(a,"pending")
    with ThreadPoolExecutor(2) as pool:
        list(pool.map(lambda _: deliver(account,key),range(2)))
    assert_state(a,"ready")
    assert_state(b,"disconnected")
    store.write_text("restricted")
    deliver(account,key)
    assert_state(a,"ready")
    deliver(account,key+"older")
    assert_state(a,"restricted")
    store.write_text("outage")
    deliver(account,key+"retry",503)
    assert_state(a,"unknown")
    store.write_text("active")
    deliver(account,key+"retry")
    assert_state(a,"ready")
    assert_state(b,"disconnected")
    check(PORT, "POST", LINK, 200, **b)
    other = "acct_oemsandbox" + b["business"].replace("-", "")
    for target, state, first, second in [
        (other, "active", "ready", "ready"),
        (account, "card", "restricted", "ready"),
        (other, "payout", "restricted", "restricted"),
        (account, "active", "ready", "restricted"),
        (other, "active", "ready", "ready"),
    ]:
        store.with_name(target).write_text(state)
        deliver(target, "evt_" + uuid4().hex, legacy=True)
        assert_state(a, first)
        assert_state(b, second)
    print("Simulated onboarding, replay, isolation, readiness loss and retry passed")

def browser_check(store):
    dashboard = Path(__file__).resolve().parents[2] / "apps/dashboard"
    origin = "http://127.0.0.1:15142"
    env = dict(PATH=os.environ["PATH"], HOME=os.environ["HOME"], VITE_OWNER="1",
               OEM_API=f"http://127.0.0.1:{PORT}")
    with subprocess.Popen(["node_modules/.bin/vite", "--host", "127.0.0.1", "--port",
                           "15142", "--strictPort"], cwd=dashboard, env=env) as vite:
        try:
            for _ in range(100):
                time.sleep(.1)
                if vite.poll() is not None:
                    raise RuntimeError("Dedicated Vite port unavailable")
                conn = HTTPConnection("127.0.0.1", 15142, timeout=1)
                try:
                    conn.request("GET", "/")
                    if conn.getresponse().status == 200:
                        break
                except OSError:
                    pass
                finally:
                    conn.close()
            else:
                raise RuntimeError("Dashboard startup timed out")
            subprocess.run(["node_modules/.bin/playwright", "test", "connect-offline.spec.ts",
                            "offer-preview.spec.ts", "payments.spec.ts", "wave-a.spec.ts",
                            "--workers=1", "--output", str(store.parent / "results")],
                           cwd=dashboard, check=True, env=dict(env, OWNER_TEST="1", PLAYWRIGHT_BASE_URL=origin,
                           OEM_TEST_PROVIDER_STATE=str(store), OEM_TEST_SIGNING_SECRET=SECRET))
        finally:
            vite.terminate()


if __name__ == "__main__":
    if not __debug__ or len(sys.argv) < 2 or sys.argv[2:] not in ([], ["--browser"], ["--lab"], ["--checkout"], ["--renewals"]):
        raise SystemExit("Run check_connect.py PATH_TO_LOCAL_API [--browser|--lab] with disposable DATABASE_URL")
    with tempfile.TemporaryDirectory() as directory:
        store = Path(directory)/"state"
        from check_controls import pause
        pause(store)
        cli = Path(directory)/"stripe"
        cli.write_text(FAKE)
        cli.chmod(0o700)
        env = dict(PATH=os.environ["PATH"], DATABASE_URL=os.environ["DATABASE_URL"],
                   APP_ENV="local", OEM_PAUSE_FILE=str(store.with_name("pauses.json")), PORT=str(PORT), OEM_FIREBASE_PROJECT="demo-oem-031",
                   OEM_SANDBOX_MONTHLY_PRICE="price_monthly", OEM_STRIPE_CLI=str(cli), OEM_STRIPE_SANDBOX_CONFIG=str(store),
                   OEM_DASHBOARD_ORIGIN="http://127.0.0.1:15141", OEM_STRIPE_WEBHOOK_SECRET=SECRET, OEM_CHECKOUT_WEBHOOK_SECRET=CHECKOUT_SECRET, OEM_BILLING_WEBHOOK_SECRET=BILLING_SECRET)
        with subprocess.Popen([sys.argv[1]],env=env,stdout=subprocess.DEVNULL) as api:
            try:
                for _ in range(100):
                    if api.poll() is not None:
                        raise RuntimeError("Isolated API failed to start")
                    try:
                        conn = HTTPConnection("127.0.0.1",PORT,timeout=1)
                        conn.request("GET","/readyz")
                        if conn.getresponse().status==200:
                            break
                    except OSError:
                        time.sleep(.1)
                    finally:
                        conn.close()
                else:
                    raise RuntimeError("Local API unavailable")
                if "--renewals" in sys.argv[2:]:
                    from check_renewals import run_renewals
                    run_renewals(store,BILLING_SECRET)
                elif "--checkout" in sys.argv[2:]:
                    from check_checkout import run_checkout
                    run_checkout(store, deliver, CHECKOUT_SECRET, BILLING_SECRET)
                elif "--lab" in sys.argv[2:]:
                    from connect_lab import serve
                    serve(store, deliver, PORT)
                else:
                    run(store)
                if "--browser" in sys.argv[2:]:
                    browser_check(store)
            finally:
                api.terminate()
