"""Advance only the private Checkout simulator. Never use a Stripe credential here."""
from concurrent.futures import ThreadPoolExecutor
from datetime import datetime, timedelta, timezone
from pathlib import Path
from uuid import UUID, uuid4
import calendar
import json
import os
import subprocess

from check_checkout import send
from check_live import check, staff_account
from check_pricing import PORT, sql

MONTHLY = "/v1/billing/monthly"
CARD = "/v1/billing/setup"


def run_renewals(store, secret):
    assert os.environ["DATABASE_URL"].endswith("@127.0.0.1:19442/oem041offline")
    password = uuid4().hex
    email, _, owner = staff_account(password=password)
    other = staff_account()[2]

    def identify(token):
        return UUID(check(PORT, "GET", "/v1/me", 200, firebase=token, business=None)[0]["id"])

    identify(owner)
    operator = identify(other)
    year = datetime.now(timezone.utc).year+2
    while calendar.isleap(year):
        year += 1
    first = datetime(year,1,31,12,tzinfo=timezone.utc)
    anchor = int(first.timestamp())
    consent = dict(revision=2,trial_revision=1)

    def new_store(plan, free=False, commerce=True):
        uid = UUID(check(PORT, "POST", "/v1/businesses", 201, dict(name="Renewal "+plan),
                         key=str(uuid4()),firebase=owner,business=None)[0]["id"])
        scope = dict(firebase=owner,business=str(uid))
        sql(f"INSERT INTO pricing_access VALUES('{uid}','{operator}',{commerce})")
        for version, action, token in [(0,"request",owner),(1,"accept",other)]:
            check(PORT,"POST","/v1/pricing",200,dict(revision=version,action=action,plan=plan),
                  firebase=token,business=str(uid))
        assert check(PORT,"GET",MONTHLY,200,**scope)[0]["next_due"]==""
        if free:
            sql(f"INSERT INTO billing_exemptions(business_id,approved_by,reason) VALUES('{uid}','{operator}','Demo free exception')")
        sql(f"""INSERT INTO trial_events(business_id,revision,request_id,recorded_at,ends_at)
          VALUES('{uid}',1,gen_random_uuid(),to_timestamp({anchor})-interval '1440 hours',to_timestamp({anchor}))""")
        return scope

    monthly = new_store("monthly")
    scope_id = monthly["business"]

    def history():
        return check(PORT,"GET",MONTHLY,200,**monthly)[0]

    def enroll(expected=200):
        return check(PORT,"POST",MONTHLY,expected,consent,**monthly)[0]

    def browser(stage):
        subprocess.run(["node_modules/.bin/playwright","test","renewal.spec.ts","--workers=1"],
                       cwd=Path(__file__).resolve().parents[2]/"apps/dashboard",check=True,
                       env=dict(os.environ,PLAYWRIGHT_BASE_URL="http://127.0.0.1:15142",
                                RENEW_EMAIL=email,RENEW_PASSWORD=password,RENEW_STAGE=stage,RENEW_YEAR=str(year)))

    assert history()["state"]=="needs_card"
    enroll(409)
    store.with_name("drop-setup").touch()
    check(PORT,"POST",CARD,503,**monthly)
    original=check(PORT,"POST",CARD,200,**monthly)[0]
    assert original["state"]=="open"
    store.with_name("expire-setup").touch()
    renewed=check(PORT,"POST",CARD,200,**monthly)[0]
    assert renewed["state"]=="open" and renewed["url"]!=original["url"]
    assert check(PORT,"POST",CARD,200,**monthly)[0]["state"]=="saved"
    assert history()["state"]=="ready" and history()["invoices"]==[]
    check(PORT,"POST",MONTHLY,409,dict(consent,trial_revision=0),**monthly)
    check(PORT,"POST",MONTHLY,400,dict(consent,amount=1),**monthly)
    check(PORT,"GET",MONTHLY,403,firebase=other,business=scope_id)
    check(PORT,"POST",MONTHLY,403,consent,firebase=other,business=scope_id)
    from check_controls import pause
    pause(store,'enrollment')
    enroll(503)
    assert history()['state']=='ready' and not list(store.parent.glob('oem-monthly-*'))
    pause(store,'checkout','refunds')
    store.with_name("lost-response").touch()
    enroll(503)
    assert history()["state"]=="pending"
    browser("confirm")
    with ThreadPoolExecutor(3) as pool:
        assert all(x["state"]=="scheduled" for x in pool.map(lambda _:enroll(),range(3)))
    files = list(store.parent.glob("oem-monthly-*"))
    assert len(files)==1
    sub = json.loads(files[0].read_text())
    assert sub["trial_end"]==anchor and sub["items"]["data"][0]["price"]["unit_amount"]==1000
    check(PORT,"POST","/v1/trial/extensions",409,dict(revision=1,days=7),firebase=other,business=scope_id)

    def notice(invoice, expected=200, kind="invoice.paid"):
        store.with_name(invoice["id"]).write_text(json.dumps([None,invoice]))
        event=dict(object="event",id="evt_"+uuid4().hex,livemode=False,type=kind,data=dict(object=invoice))
        for _ in range(2):
            send(event,secret,endpoint="/v1/billing/webhooks",expected=expected)

    issued = {}
    def advance(now):
        for month in range(1,now.month+1):
            due=first.replace(month=month,day=min(31,calendar.monthrange(year,month)[1]))
            if now<due or due in issued:
                continue
            start=int(due.timestamp())
            invoice=dict(id="in_"+uuid4().hex,customer=sub["customer"],object="invoice",currency="usd",
                         amount_paid=sub["items"]["data"][0]["price"]["unit_amount"],livemode=False,status="paid",
                         parent=dict(subscription_details=dict(subscription=sub["id"])),
                         lines=dict(data=[dict(period=dict(start=start))]),status_transitions=dict(paid_at=start))
            issued[due]=invoice
            notice(invoice)

    pause(store,'checkout','enrollment','refunds','transfers')
    advance(first-timedelta(seconds=1))
    assert not history()["invoices"] and not issued
    advance(first)
    item=issued[first]
    assert len(history()["invoices"])==1 and history()["next_due"]==f"{year}-02-28T12:00:00Z"
    notice(dict(item,id="in_"+uuid4().hex,amount_paid=999),503)
    notice(dict(item,id="in_"+uuid4().hex,parent=dict(subscription_details=dict(subscription="sub_wrong"))),503)
    notice(dict(item,id="in_"+uuid4().hex))
    advance(first.replace(month=2,day=28))
    notice(item)
    result=history()
    assert [r["cents"] for r in result["invoices"]]==[1000,1000]
    assert result["next_due"]==f"{year}-03-31T12:00:00Z"
    assert sql(f"SELECT count(*),sum(amount_minor) FROM payment_ledger WHERE business_id='{scope_id}'")=="2|2000"
    browser("paid")
    pause(store)
    for plan,free in [("monthly",True),("sales",False)]:
        scope=new_store(plan,free)
        state=check(PORT,"GET",MONTHLY,200,**scope)[0]
        assert state["state"]==("free" if free else "not_required") and state["invoices"]==[]
        check(PORT,"POST",MONTHLY,409,consent,**scope)
        assert check(PORT,"POST",CARD,200,**scope)[0]["state"]=="not_required"
    assert len(list(store.parent.glob("oem-monthly-*")))==1
    print("Verified 60-day trial, one schedule, two $10 receipts, UTC month-end recovery and no free or sales-only subscription")
    sql((Path(__file__).resolve().parents[2]/"api/local/billing_review.sql").read_text())
    # 04.7. Advance only newly created fixture rows. No clock input on the API.
    def exercise(scope, subscription, commerce):
        uid = scope["business"]
        def access():
            return check(PORT,"GET",MONTHLY,200,**scope)[0]["access"]
        def visible():
            return sql(f"SELECT local_public_site('{uid}')") == "t"
        def cycle(month):
            start=int(first.replace(month=month,day=1).timestamp())
            return dict(item, id="in_"+uuid4().hex,customer=subscription["customer"],
                        parent=dict(subscription_details=dict(subscription=subscription["id"])),
                        lines=dict(data=[dict(period=dict(start=start))]),status_transitions=dict(paid_at=start))
        def miss(inv, code=200):
            notice(dict(inv,status="open",attempted=True,amount_remaining=1000,amount_paid=0,
                        status_transitions={}),code,"invoice.payment_failed")
        def advance_days(inv,days):
            start=inv["status_transitions"]["paid_at"]
            sql(f"UPDATE billing_failures SET failed_at=now()-interval '{days} days' WHERE business_id='{uid}' AND period_start={start}")
        def decision(inv, action, evidence="", actor=operator, deny=False):
            start=inv["status_transitions"]["paid_at"]
            statement=f"PERFORM local_review('{uid}','{actor}',{start},'{action}','Fixture review'{evidence});"
            if deny:
                assert sql(f"""DO $$ BEGIN {statement} RAISE EXCEPTION 'unexpected approval' USING ERRCODE='22000';
                  EXCEPTION WHEN raise_exception OR check_violation THEN NULL; END $$""")==""
            else:
                sql(f"DO $$ BEGIN {statement} END $$")

        if commerce:
            product=check(PORT,"POST","/v1/products",201,dict(name="Clock",slug="clock",unit_price_minor=1000),**scope)[0]["id"]
            order=check(PORT,"POST","/v1/orders",201,dict(items=[dict(product_id=product,quantity=1)]),key=str(uuid4()),**scope)[0]["id"]
            sql(f"""INSERT INTO checkout_offers VALUES('{uid}','{product}',5,0,0,0);
              INSERT INTO stripe_accounts VALUES('{uid}','acct_clock{UUID(uid).hex}','ready',now(),gen_random_uuid(),NULL)""")
            def checkout(status):
                check(PORT,"POST","/v1/checkout",status,dict(order_id=order),**scope)
        failed=cycle(3)
        miss(dict(failed,parent=dict(subscription_details=dict(subscription="sub_wrong"))),503)
        assert access()=="active" and visible()
        miss(failed)
        assert access()=="grace" and visible()
        if commerce:
            browser("failed")
        advance_days(failed,7)
        miss(failed)
        assert access()==("checkout_paused" if commerce else "grace") and visible()
        if commerce:
            checkout(409)
        advance_days(failed,14)
        assert access()=="suspended" and not visible()
        decision(failed,"close",deny=True)
        decision(failed,"extend",actor=uuid4(),deny=True)
        decision(failed,"extend")
        assert access()=="extended" and visible()
        sql(f"UPDATE billing_reviews SET reviewed_at=now()-interval '7 days' WHERE business_id='{uid}'")
        assert access()=="suspended" and not visible()
        second=cycle(4)
        miss(second)
        notice(second)
        assert access()=="suspended"
        notice(failed)
        miss(failed)
        assert access()=="active" and visible()
        if commerce:
            checkout(200)
            # An accepted informational replacement turns off new and resumed checkout.
            def change(actor,version,action,plan,code=200):
                return check(PORT,"POST","/v1/pricing",code,dict(revision=version,action=action,plan=plan),firebase=actor,business=uid)[0]
            status_file=store.with_name(subscription['id'])
            status_file.write_text(json.dumps(dict(subscription,status='active',cancel_at_period_end=False)))
            change(owner,2,'request','info')
            assert change(other,3,'accept','info')['active']=='info'
            checkout(409)
            change(owner,4,'request','monthly')
            change(other,5,'accept','monthly')
            checkout(200)
        # A separate cycle reaches review. Closure must survive late payment.
        for month,days,stage in [(5,0,"grace"),(6,7,"checkout_paused" if commerce else "grace"),
                                 (7,14,"suspended"),(8,60,"review")]:
            overdue=cycle(month)
            miss(overdue)
            advance_days(overdue,days)
            assert access()==stage
            notice(overdue)
            assert access()=="active" and visible()
        last=cycle(9)
        miss(last)
        advance_days(last,60)
        evidence=",'cleared: no succession claims','cleared: no open obligations','Domain held','Retain records'"
        decision(last,"close",evidence,deny=True)
        assert access()=="review" and not visible()
        decision(last,"close",evidence.replace("cleared: no succession claims","pending succession"),deny=True)
        decision(last,"close",deny=True)
        decision(last,"close",evidence)
        notice(last)
        assert access()=="closed" and not visible()
        if commerce:
            checkout(409)
        assert sql(f"SELECT count(*) FROM billing_reviews WHERE business_id='{uid}'")=="2"
        assert sql(f"SELECT count(*) FROM billing_notices WHERE business_id='{uid}' AND stage='review' AND period_start={last['status_transitions']['paid_at']}")=="1"
        assert len(check(PORT,"GET",MONTHLY,200,**scope)[0]["invoices"])==(9 if commerce else 7)

        if commerce:
            change(owner,6,'request','cancelled')
            change(other,7,'accept','cancelled',409)
            status_file.write_text(json.dumps(dict(subscription,status='canceled')))
            assert change(other,7,'accept','cancelled')['active']=='cancelled'
            assert len(check(PORT,'GET',MONTHLY,200,**scope)[0]['invoices'])==9
            assert sql(f"SELECT count(*) FROM checkout_orders WHERE business_id='{uid}'")=='1'

    exercise(monthly,sub,True)
    info=new_store("monthly",commerce=False)
    for state in ("open","saved"):
        assert check(PORT,"POST",CARD,200,**info)[0]["state"]==state
    check(PORT,"POST",MONTHLY,200,consent,**info)
    info_sub=json.loads(next(p for p in store.parent.glob("oem-monthly-*") if p!=files[0]).read_text())
    exercise(info,info_sub,False)
    print("Verified owner notices, commerce and informational access, override, recovery and reviewed closure")

