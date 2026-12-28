"""Drop both webhook deliveries and verify the scheduler repairs them in the offline lab."""
import json
import os
from pathlib import Path
import sys
from uuid import uuid4
from check_pricing import sql

sys.path.insert(0,str(Path(__file__).resolve().parents[2]/'workers'))
from reconcile import tick


def recover(store,business,account,ref,session,params):
    customer='cus_'+business.hex
    invoice='in_'+uuid4().hex
    sql(f"""INSERT INTO billing_setup(business_id,customer_id,session_id,method_id,request_id)
      VALUES('{business}','{customer}','cs_test_{uuid4().hex}','pm_{uuid4().hex}',gen_random_uuid())""")
    store.with_name(ref).write_text(json.dumps([account,session,params]))
    store.with_name(invoice).write_text(json.dumps([None,dict(object='invoice',id=invoice,
        customer=customer,status='paid',livemode=False,currency='usd',amount_paid=1000)]))
    os.environ.update(OEM_API_BINARY=sys.argv[1],OEM_STRIPE_CLI=str(store.parent/'stripe'),
        OEM_STRIPE_SANDBOX_CONFIG=str(store),OEM_RECONCILE_ACCOUNT=account,
        OEM_RECONCILE_CUSTOMER=customer,APP_ENV='local')
    state={}
    messages=[]
    tick(state,0,send=messages.append)
    assert len(messages)==1 and '3 repairs' in messages[0],messages
    tick(state,900,send=messages.append)
    assert state['count']==0 and not state['issues']
    assert sql(f"SELECT count(*) FROM fulfillment_work WHERE business_id='{business}'")=='1'
    assert sql(f"SELECT count(*) FROM payment_ledger WHERE business_id='{business}'")=='2'
    tick(state,86400,send=messages.append)
    assert len(messages)==1, messages
    def ambiguous(full):
        return dict(repairs=0,critical=['paid-suspended'])
    for second in [87300,88200]:
        tick(state,second,ambiguous,messages.append)
    assert len(messages)==2 and 'critical' in messages[-1]
    print('Recovered dropped order and invoice, queued fulfillment once, deduplicated critical notices and daily digest')
