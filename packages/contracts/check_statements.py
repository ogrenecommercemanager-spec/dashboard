"""Exercise reporting against the signed checkout and refund fixtures."""
from pathlib import Path
from uuid import UUID, uuid4
import os
import subprocess
from check_live import check, staff_account
from check_pricing import PORT, sql


def verify(scope, email, password, employee, store):
    business=UUID(scope['business'])
    month=sql("SELECT to_char(now() AT TIME ZONE 'UTC','YYYY-MM')")
    year,number=map(int,month.split('-'))
    period=dict(year=year,month=number)
    path='/v1/statements'

    def view(token,code=200,body=period):
        return check(PORT,'POST',path,code,body,firebase=token,business=str(business))[0]

    owner=scope['firebase']
    address,_,operator=staff_account(password=password)
    uid=UUID(check(PORT,'GET','/v1/me',200,firebase=operator,business=None)[0]['id'])
    view(operator,403)
    view(employee,403)
    view(owner,400,dict(period,month=13))
    view(owner,400,dict(period,side='operator'))
    sql(f"UPDATE pricing_access SET operator_id='{uid}' WHERE business_id='{business}'")
    assert view(operator)['earnings']=='' and view(owner)['proceeds']==''
    sql(f"""INSERT INTO statement_inputs VALUES
     ('{business}','{month}-01','merchant_cost',200,'fixture-processor'),
     ('{business}','{month}-01','oem_cost',125,'fixture-platform'),
     ('{business}','{month}-01','external_fee_credit',10,'fixture-external-credit')""")
    public=dict(losses='0',transfers='0',period=month,sales='23000',refunds='23000',subscriptions='1000',fees='20',
                credits='20',merchant_cost='200',proceeds='-1200',needs_review=True)
    assert view(owner)==dict(public,side='owner',earnings='',oem_cost='')
    assert view(operator)==dict(public,side='operator',earnings='875',oem_cost='125')
    previous=view(operator,body=dict(year=year-1,month=number))
    assert previous['sales']==previous['subscriptions']==previous['credits']=='0'
    assert previous['earnings']==''
    target='/v1/merchant-transfers'
    body=dict(cents=325,reason='Service adjustment',request_id=str(uuid4()))
    def transfer(actor,status,**values):
        return check(PORT,'POST',target,status,dict(body,**values),firebase=actor,business=str(business))[0]
    transfer(operator,403)
    sql(f"UPDATE pricing_access SET transfer_actor='{uid}' WHERE business_id='{business}'")
    from check_controls import pause
    pause(store,'transfers')
    transfer(operator,503)
    pause(store)
    transfer(owner,403)
    transfer(employee,403)
    transfer(operator,400,cents=0)
    transfer(operator,400,destination='acct_spoofed')
    subprocess.run(['node_modules/.bin/playwright','test','statement.spec.ts','--workers=1'],
        cwd=Path(__file__).resolve().parents[2]/'apps/dashboard',check=True,
        env=dict(os.environ,PLAYWRIGHT_BASE_URL='http://127.0.0.1:15142',REPORT_OWNER=email,
                 REPORT_OPERATOR=address,REPORT_PASSWORD=password,REPORT_BUSINESS=str(business),REPORT_MONTH=month))
    print('Verified statements: USD 230 gross and refunded, USD 8.75 OEM net, USD -12 merchant net')
    key=sql(f"SELECT request_id FROM merchant_transfers WHERE business_id='{business}'")
    assert transfer(operator,200,request_id=key)['cents']==325
    transfer(operator,409,request_id=key,cents=1)
    assert view(owner)==dict(public,side='owner',earnings='',oem_cost='',transfers='325',proceeds='-875')
    assert view(operator)==dict(public,side='operator',earnings='550',oem_cost='125',transfers='325',proceeds='-875')
    print('Verified single USD 3.25 transfer despite lost response and replay, OEM net 5.50 and merchant net -8.75')
    return operator
