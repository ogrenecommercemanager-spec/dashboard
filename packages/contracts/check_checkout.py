"""Run via check_connect.py --checkout with the disposable oem041offline database."""
from concurrent.futures import ThreadPoolExecutor
from http.client import HTTPConnection
from uuid import UUID, uuid4
import hashlib
import hmac
import json
import os
from pathlib import Path
import subprocess
import time

from check_live import check, staff_account
from check_pricing import sql, PORT


def send(event, secret, corrupt=False, *, endpoint="/v1/checkout/webhooks", expected=200):
    body = json.dumps(event).encode()
    now = str(int(time.time()))
    signature = hmac.new(secret.encode(), now.encode()+b"."+body, hashlib.sha256).hexdigest()
    conn = HTTPConnection("127.0.0.1", PORT, timeout=5)
    conn.request("POST", endpoint, body + (b" " if corrupt else b""),
                 {"Stripe-Signature": f"t={now},v1={signature}"})
    res = conn.getresponse()
    assert res.status == (401 if corrupt else expected), res.status
    res.read()
    conn.close()


def run_checkout(store, deliver, secret, billing_secret):
    assert os.environ["DATABASE_URL"].endswith("@127.0.0.1:19442/oem041offline")
    password = uuid4().hex
    email, _, token = staff_account(password=password)
    actor = UUID(check(PORT, "GET", "/v1/me", 200, firebase=token, business=None)[0]["id"])
    store.write_text("active")
    reporter = None
    foreign = None
    for plan, trial, fee, free in [
        ("sales", False, 10, False), ("monthly", False, 0, False),
        ("hybrid", True, 0, False), ("hybrid", False, 10, False),
        ("hybrid", False, 0, True),
    ]:
        business = UUID(check(PORT,"POST","/v1/businesses",201,dict(name="Checkout "+plan),
                              firebase=token,business=None,key=str(uuid4()))[0]["id"])
        scope = dict(firebase=token,business=str(business))
        if reporter:
            check(PORT,'POST','/v1/statements',403,dict(year=2026,month=12),firebase=reporter,business=str(business))
        account = "acct_oemsandbox"+business.hex
        check(PORT,"POST","/v1/stripe/onboarding-link",200,**scope)
        product = UUID(check(PORT,"POST","/v1/products",201,
                       dict(name="Maple box",slug="maple-box",unit_price_minor=11000),**scope)[0]["id"])
        # Synthetic accepted terms and publication timestamps. Negotiation itself
        # is exercised with two real emulator sessions by check_pricing.py.
        days = 1 if trial else 61
        sql(f"""INSERT INTO pricing_access(business_id,commerce) VALUES('{business}',true);
          INSERT INTO pricing_events(business_id,revision,actor_id,side,action,plan,request_id)
          VALUES('{business}',1,'{actor}','owner','accept','{plan}',gen_random_uuid());
          INSERT INTO trial_events(business_id,revision,request_id,recorded_at,ends_at)
          VALUES('{business}',1,gen_random_uuid(),now()-interval '{days} days',now()+interval '{60-days} days');
          INSERT INTO checkout_offers VALUES('{business}','{product}',1,1000,800,700);""")

        if free:
            reviewer = UUID(check(PORT, "GET", "/v1/me", 200, firebase=staff_account()[2], business=None)[0]["id"])
            sql(f"""INSERT INTO billing_exemptions(business_id,approved_by,reason)
                    VALUES('{business}','{reviewer}','Permanent hybrid exemption fixture')""")
            assert check(PORT, "GET", "/v1/billing/monthly", 200, **scope)[0]["state"] == "free"

        def draft():
            return check(PORT,"POST","/v1/orders",201,dict(items=[dict(product_id=str(product),quantity=1)]),
                         key=str(uuid4()),**scope)[0]["id"]

        def checkout(order, status=200, **extra):
            return check(PORT,"POST","/v1/checkout",status,dict(order_id=order,**extra),**scope)[0]

        orders = [draft(),draft()]
        checkout(orders[0],409,paid_only=True)
        checkout(orders[0],409)
        deliver(account,"evt_"+uuid4().hex)
        checkout(orders[0],400,total=1)
        if foreign:
            checkout(foreign,409)
            check(PORT,'POST','/v1/refunds',409,dict(order_id=foreign,prior=0,amount=1),**scope)
        foreign = orders[0]
        sql(f"UPDATE products SET unit_price_minor=9999 WHERE id='{product}'")
        checkout(orders[0],409)
        sql(f"UPDATE products SET unit_price_minor=11000 WHERE id='{product}'")

        if plan=='monthly':
            interrupted=draft()
            store.with_name('drop-order').touch()
            checkout(interrupted,503)
            held=checkout(interrupted)
            sql(f"UPDATE products SET unit_price_minor=12000 WHERE id='{product}'")
            assert checkout(interrupted)==held
            sql(f"UPDATE checkout_orders SET created_at=now()-interval '15 minutes' WHERE order_id='{interrupted}'")
            checkout(interrupted,409)
            assert sql(f"SELECT released_at IS NOT NULL FROM checkout_orders WHERE order_id='{interrupted}'")=='t'
            checkout(interrupted,409)
            sql(f"UPDATE products SET unit_price_minor=11000 WHERE id='{product}'")
            print('Lost checkout response recovered, quote held through price change, expired stock released once')

        from check_controls import pause
        pause(store,'checkout')
        checkout(orders[0],503)
        pause(store,'enrollment','refunds')
        def reserve(order):
            try:
                return order, checkout(order)
            except AssertionError as exc:
                if exc.args != (("POST","/v1/checkout",200,409),):
                    raise
                return order, None

        with ThreadPoolExecutor(2) as pool:
            attempts = list(pool.map(reserve, orders))
        [(order, result)] = [(o,r) for o,r in attempts if r]
        assert checkout(order) == result
        assert result["total"] == 11500 and result["merchandise"] == 10000
        assert result["fee"] == fee and result["rate"] == (10 if fee else 0)
        ref = result["url"].split("/")[-1]
        owner, session, params = json.loads(store.with_name(ref).read_text())
        assert owner == account
        assert params.get("payment_intent_data[application_fee_amount]") == (str(fee) if fee else None)
        session.update(status="complete",payment_status="paid",payment_intent="pi_"+uuid4().hex)
        event = dict(object="event",id="evt_"+uuid4().hex,livemode=False,account=account,
                     type="checkout.session.completed",data=dict(object=session))
        send(event,secret,True)
        send(dict(event,account="acct_wrong"),secret)
        send(dict(event,livemode=True),secret)
        send(dict(event,type="invoice.paid"),secret)
        for bad in [dict(currency="eur"),dict(amount_total=10000),dict(payment_status="unpaid"),
                    dict(id="cs_test_ABC"),dict(mode="setup"),dict(client_reference_id=str(uuid4()))]:
            send(dict(event,data=dict(object=dict(session,**bad))),secret)
        assert checkout(order)["paid"] is False
        pause(store,'checkout','enrollment','refunds','transfers')
        if plan == "sales":
            from check_replay import exercise
            pause(store)
            exercise(store,secret,billing_secret,event,params,scope,checkout,send)
        if plan=='monthly':
            from check_reconcile import recover
            recover(store,business,account,ref,session,params)
            assert checkout(order)['paid']
        send(event,secret)
        send(event,secret)
        assert checkout(order)["paid"] is True
        if plan=='monthly':
            check(PORT,'POST','/v1/refunds',503,dict(order_id=order,prior=0,amount=100),**scope)
            assert sql(f"SELECT count(*) FROM refund_requests WHERE business_id='{business}'")=='0'
            print('Emergency stops preserved payment retrieval, reconciliation and invoice intake')
        pause(store)
        spare=next(o for o in orders if o!=order)
        if plan=="sales":
            assert checkout(order)['restocked']==1
            spare_id=checkout(spare)['url'].split('/')[-1]
        else:
            checkout(spare,409)
        if plan=='hybrid' and not trial and not free:
            from check_exceptions import verify_risk
            verify_risk(store,scope,secret,session,account,product,draft,checkout,send)
        if plan=='monthly' or (plan=='hybrid' and trial):
            # Monthly has queued work. A trial order tests returns after shipment.
            shipped=plan=='hybrid'
            if shipped:
                checkout(order,409,shipped=True)
                check(PORT,"POST",f"/v1/orders/{order}/fulfillment",200,
                      dict(status="shipped",tracking="DEMO-1042",quantity=1),**scope)
                assert checkout(order)['shipped']
                checkout(order,409,shipped=False)
            fixture=store.with_name('refund-state')
            fixture.write_text(json.dumps(dict(account=account,intent=session['payment_intent'],returned=0,credited=0)))
            def refund(prior,amount,expected=200,**options):
                return check(PORT,'POST','/v1/refunds',expected,dict(order_id=order,prior=prior,amount=amount,**options),**scope)[0]
            refund(0,100,409,units=2)
            if shipped:
                refund(0,100,409,units=1)
            assert refund(0,100,units=0)['restocked']==0
            assert refund(100,11400)['restocked']==int(not shipped)
            if shipped:
                checkout(order,409,sellable_total=2)
                for _ in range(2):
                    assert checkout(order,sellable_total=1)['restocked']==1
                checkout(order,409,sellable_total=0)
            else:
                assert sql(f"SELECT canceled_at IS NOT NULL FROM fulfillment_work WHERE order_id='{order}'")=='t'
                assert checkout(draft())['total']==11500
            print('Verified full refund inventory and shipment state',shipped)
        if plan=='hybrid' and not trial and free:
            fixture=store.with_name('refund-state')
            fixture.write_text(json.dumps(dict(account=account,intent=session['payment_intent'],returned=0,credited=0)))
            body=dict(order_id=order,amount=2500,prior=0,units=1)
            for _ in range(2):
                assert check(PORT,'POST','/v1/refunds',200,body,**scope)[0]['restocked']==1
            check(PORT,'POST','/v1/refunds',409,dict(body,units=0),**scope)
        print("Verified",plan,"trial",trial,"permanent free",free,"fee",fee)
        if plan=="sales" and os.getenv("CHECKOUT_BROWSER")=="1":
            sql(f"UPDATE checkout_offers SET stock=2 WHERE business_id='{business}'")
            marker = store.with_name("buyer-ready")
            with subprocess.Popen(["node_modules/.bin/playwright","test","buyer.spec.ts","--workers=1"],
                    cwd=Path(__file__).resolve().parents[2]/"apps/dashboard",
                    env=dict(os.environ,PLAYWRIGHT_BASE_URL="http://127.0.0.1:15142",
                             BUYER_MARKER=str(marker),BUYER_EMAIL=email,BUYER_PASSWORD=password)) as browser:
                for _ in range(200):
                    if marker.exists() or browser.poll() is not None:
                        break
                    time.sleep(.1)
                assert marker.exists()
                hosted_id = marker.read_text()
                assert hosted_id.startswith("cs_test_") and hosted_id[8:].isalnum()
                account_id, hosted, _ = json.loads(store.with_name(hosted_id).read_text())
                hosted.update(status="complete",payment_status="paid",payment_intent="pi_"+uuid4().hex)
                send(dict(event,id="evt_"+uuid4().hex,account=account_id,data=dict(object=hosted)),secret)
                for _ in range(150):
                    if marker.with_suffix(".paid").exists() or browser.poll() is not None:
                        break
                    time.sleep(.1)
                assert marker.with_suffix(".paid").exists()
                charge = "ch_"+uuid4().hex
                refund = dict(object="refund", id="re_"+uuid4().hex, amount=1500, status="succeeded",
                              charge=charge, payment_intent=hosted["payment_intent"],currency="usd")
                current = dict(object="charge",id=charge,metadata=dict(oem_order_id=hosted["client_reference_id"]),
                               payment_intent=hosted["payment_intent"],currency="usd",amount_captured=11500,
                               livemode=False,paid=True,captured=True,status="succeeded",refunds=dict(has_more=False,data=[refund]))
                store.with_name(hosted_id).write_text(json.dumps([account_id,hosted,{}]))
                store.with_name(charge).write_text(json.dumps([account_id,current]))
                fixture=store.with_name('refund-state')
                fixture.write_text(json.dumps(dict(account=account_id,intent=hosted['payment_intent'],returned=1500,credited=0)))
                send(dict(event,id="evt_"+uuid4().hex,account=account_id,type="refund.created",data=dict(object=refund)),secret)
                assert browser.wait(timeout=35)==0
                state=json.loads(fixture.read_text())
                assert state['returned']==11500 and state['credited']==10
                assert len([k for k in state if k.startswith('oem-refund-')])==4
                payload=dict(order_id=hosted['client_reference_id'],prior=5750,amount=5750)
                assert check(PORT,'POST','/v1/refunds',200,payload,**scope)[0]['refunded']==11500
                check(PORT,'POST','/v1/refunds',409,dict(payload,amount=1),**scope)
                check(PORT,'POST','/v1/refunds',409,dict(payload,prior=11500,amount=1),**scope)
                employee_email,_,employee=staff_account()
                invitation=check(PORT,'POST','/v1/invitations',201,dict(email=employee_email,role='employee'),**scope)[0]
                check(PORT,'POST','/v1/invitations/accept',201,invitation,firebase=employee,business=None)
                check(PORT,'POST','/v1/refunds',403,payload,firebase=employee,business=str(business))
                assert sql(f"SELECT sum(fee_credit),count(*) FROM refund_requests WHERE business_id='{business}'")=='10|2'
                from check_statements import verify
                reporter=verify(scope,email,password,employee,store)
                order=spare
                _,session,_=json.loads(store.with_name(spare_id).read_text())
                session.update(status="complete",payment_status="paid",payment_intent="pi_"+uuid4().hex)
                send(dict(event,id="evt_"+uuid4().hex,data=dict(object=session)),secret)
                assert checkout(order)['paid']
                fixture.write_text(json.dumps(dict(account=account,intent=session['payment_intent'],returned=0,credited=0)))
                early=dict(order_id=order,prior=0,amount=5750,expect_credit=True)
                check(PORT,'POST','/v1/refunds',503,early,**scope)
                checkout(order,409,shipped=True)
                # Move the payment past cutoff before retrying the lost fee response.
                sql(f"UPDATE payment_ledger SET recorded_at=now()-interval '24 hours' WHERE order_id='{order}' AND action='capture'")
                assert check(PORT,'POST','/v1/refunds',200,early,**scope)[0]['refunded']==5750
                prior=checkout(order,paid_only=True)['refunded']
                assert prior==5750 and json.loads(fixture.read_text())['credited']==5
                late=dict(order_id=order,prior=prior,amount=11500-prior,expect_credit=True)
                check(PORT,'POST','/v1/refunds',409,late,**scope)
                assert check(PORT,'POST','/v1/refunds',200,dict(late,expect_credit=False),**scope)[0]['restocked']==1
                assert json.loads(fixture.read_text())['credited']==5
                print('Verified late sale refund with no fee credit')
                print('Verified dashboard refunds, dropped fee response, replay, staff denial and 10 cents returned')
