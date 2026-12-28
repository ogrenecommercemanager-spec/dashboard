"""Connected account loss, payment and payout isolation fixtures."""
import json
from uuid import UUID,uuid4
from check_live import check,staff_account
from check_pricing import PORT,sql


def verify_risk(store,scope,secret,session,account,product,draft,checkout,send):
    business=UUID(scope['business'])
    operator=staff_account()[2]
    uid=UUID(check(PORT,'GET','/v1/me',200,firebase=operator,business=None)[0]['id'])
    sql(f"""UPDATE pricing_access SET operator_id='{uid}' WHERE business_id='{business}';
       UPDATE checkout_offers SET stock=5 WHERE business_id='{business}'""")
    def notify(kind,resource):
        store.with_name(resource['id']).write_text(json.dumps([account,resource]))
        event=dict(object='event',id='evt_'+uuid4().hex,livemode=False,type=kind,
                   account=account,data=dict(object=resource))
        for _ in range(2):
            send(event,secret)
    def issue(text):
        for token in (operator,scope['firebase']):
            assert text in check(PORT,'GET','/v1/pricing',200,firebase=token,business=str(business))[0]['payment_issue']
    reference=session['payment_intent']
    fixture=store.with_name('refund-state')
    fixture.write_text(json.dumps(dict(account=account,intent=reference,returned=0,credited=0)))
    dispute=dict(id='dp_'+uuid4().hex,object='dispute',payment_intent=reference,livemode=False,
                 currency='usd',status='needs_response',amount=11500)
    notify('charge.dispute.created',dispute)
    issue('evidence')
    notify('charge.dispute.closed',dict(dispute,status='won'))
    notify('charge.dispute.closed',dict(dispute,id='dp_'+uuid4().hex,status='lost'))
    issue('Repeated disputes')
    assert json.loads(fixture.read_text())['credited']==10
    assert sql(f"SELECT sum(credit),count(fee_refund) FROM payment_exceptions WHERE business_id='{business}'")=='10|1'
    month=sql("SELECT to_char(now() AT TIME ZONE 'UTC','YYYY-MM')")
    report=check(PORT,'POST','/v1/statements',200,dict(year=int(month[:4]),month=int(month[5:])),**scope)[0]
    assert (report['losses'],report['credits'],report['refunds'])==('11500','10','0')
    another=draft()
    checkout(another)
    before=check(PORT,'GET','/v1/billing/monthly',200,**scope)[0]
    for code,warning in [('account_closed','payout account'),('insufficient_funds','insufficient funds')]:
        notify('payout.failed',dict(id='po_'+uuid4().hex,object='payout',livemode=False,status='failed',failure_code=code))
        issue(warning)
        checkout(another,409)
        sql(f"UPDATE payment_exceptions SET cleared_at=now() WHERE business_id='{business}' AND kind IN ('payout','funds')")
        checkout(another)
    notify('account.application.deauthorized',dict(id='ca_'+uuid4().hex,object='application'))
    issue('Reconnect Stripe')
    checkout(another,409)
    assert check(PORT,'GET','/v1/billing/monthly',200,**scope)[0]==before
    print('Disputes, 10-cent lost fee credit, risk review, payout holds, disconnection and billing isolation passed')
