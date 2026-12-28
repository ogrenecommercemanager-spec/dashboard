"""Synthetic event ordering tests called only within the isolated Checkout harness."""
from concurrent.futures import ThreadPoolExecutor
from uuid import UUID, uuid4
import json

from check_pricing import sql


def exercise(store, purchase_key, invoice_key, checkout_event, params, scope, checkout, send):
    business = UUID(scope["business"])
    session = checkout_event["data"]["object"]
    order = UUID(session["client_reference_id"])
    assert params["payment_intent_data[metadata][oem_order_id]"] == str(order)
    account = checkout_event["account"]
    intent = session["payment_intent"]
    customer = "cus_" + business.hex
    invoice = "in_" + uuid4().hex
    charge = "ch_" + uuid4().hex
    billing = "/v1/billing/webhooks"

    def event(kind, obj, **extra):
        return dict(object="event", id="evt_"+uuid4().hex, livemode=False, type=kind,
                    data=dict(object=obj), **extra)

    def ledger():
        return sql(f"""SELECT action,count(*),sum(amount_minor) FROM payment_ledger
            WHERE business_id='{business}' GROUP BY action ORDER BY action""").splitlines()

    sql(f"""INSERT INTO billing_setup(business_id,customer_id,session_id,method_id,request_id)
        VALUES('{business}','{customer}','cs_test_{uuid4().hex}','pm_{uuid4().hex}',gen_random_uuid())""")
    opened = dict(object="invoice", id=invoice, customer=customer, currency="usd",
                  livemode=False, status="open", amount_paid=0)
    paid = dict(opened, status="paid", amount_paid=1000)
    old = event("invoice.payment_failed", opened)
    new = event("invoice.paid", paid)
    send(new, purchase_key, endpoint=billing, expected=401)
    send(checkout_event, invoice_key, endpoint=billing)
    send(new, purchase_key)
    send(new, invoice_key, endpoint=billing, expected=503)
    assert not ledger()
    invoice_file = store.with_name(invoice)
    invoice_file.write_text(json.dumps([None, opened]))
    send(new, invoice_key, endpoint=billing)
    assert not ledger()
    invoice_file.write_text(json.dumps([None, dict(paid, customer="cus_other")]))
    send(old, invoice_key, endpoint=billing, expected=503)
    invoice_file.write_text(json.dumps([None, paid]))
    with ThreadPoolExecutor(3) as pool:
        list(pool.map(lambda e: send(e,invoice_key,endpoint=billing), [old,new,new]))
    assert ledger() == ["invoice|1|1000"]
    assert not checkout(str(order))["paid"]

    def refund(amount, status="succeeded"):
        return dict(object="refund",id="re_"+uuid4().hex,charge=charge,payment_intent=intent,
                    status=status,amount=amount,currency="usd")

    first = refund(1500)
    second = refund(10000,"pending")
    current = dict(object="charge",id=charge,metadata=dict(oem_order_id=str(order)),
                   payment_intent=intent,currency="usd",amount_captured=11500,
                   livemode=False,paid=True,captured=True,status="succeeded")
    earlier = event("charge.succeeded", current, account=account)
    notice = event("refund.updated",first,account=account)

    def provider(*refunds):
        obj = dict(current,refunds=dict(has_more=False,data=list(refunds)))
        store.with_name(charge).write_text(json.dumps([account,obj]))

    store.with_name(session["id"]).write_text(json.dumps([account,session,params]))
    send(notice,invoice_key,expected=401)
    send(notice,purchase_key,expected=503)
    provider(first,refund(10001))
    send(notice,purchase_key,expected=503)
    assert ledger() == ["invoice|1|1000"] and not checkout(str(order))["paid"]
    provider(first,second)
    with ThreadPoolExecutor(3) as pool:
        list(pool.map(lambda e: send(e,purchase_key),[notice,notice,dict(notice,id="evt_"+uuid4().hex)]))
    assert ledger() == ["capture|1|11500","invoice|1|1000","refund|1|-1500"]
    assert checkout(str(order))["refunded"] == 1500
    last = dict(second,status="succeeded")
    store.with_name(charge).write_text(json.dumps([account,dict(current, refunds=dict(has_more=True,data=[last]))]))
    send(earlier,purchase_key,expected=503)
    assert checkout(str(order))["refunded"] == 1500
    store.with_name(last["id"]).write_text(json.dumps([account,charge,dict(object="list",has_more=False,data=[first])]))
    send(earlier,purchase_key)
    send(event("charge.refunded",current,account=account),purchase_key)
    send(checkout_event,purchase_key)
    send(old,invoice_key,endpoint=billing)
    assert ledger() == ["capture|1|11500","invoice|1|1000","refund|2|-11500"]
    assert checkout(str(order))["refunded"] == 11500
    print("Replay verified: isolated invoice, rollback, concurrent refund-first delivery and full refund")
