import {buildSync} from 'esbuild'
import {join} from 'node:path'
import assert from 'node:assert/strict'
import {writeFileSync} from 'node:fs'

const A='10000000-0000-4000-8000-000000000001'
const B='10000000-0000-4000-8000-000000000002'
export async function exerciseDomains({context,page,domains,site,upstream,click,run}) {
  const url=upstream+'/v1/domains'
  const {facts,zone,snapshots,clock}=domains
  const record=(host,business=A)=>snapshots.get(business).domains[host]
  const events=[]
  async function post(hostname,action,extra={},expected=200,business=A,token=business===A?'fixture-a':'fixture-b') {
    const response=await context.request.post(url,{headers:{Authorization:'Bearer '+token,'X-Business-Id':business},
      data:{hostname,action,...extra}})
    const result=await response.json()
    events.push({hostname,action,status:response.status(),request:response.headers()['x-request-id']})
    if (expected) assert.equal(response.status(),expected,action+' '+hostname+': '+JSON.stringify(result))
    return result
  }
  const consent=q=>({approval:q.quote_id,accepted_minor:q.contribution_minor})
  const host='cedar.test'
  await post(host,'quote',{},403,A,'fixture-b')
  await post('https://cedar.test','connect',{},400)
  await post(host,'quote',{price:1},400)
  assert.equal((await post('limit.test','quote')).contribution_minor,0)
  facts('cent.test').price=2001
  const cent=await post('cent.test','quote')
  assert.equal(cent.contribution_minor,1)
  await post('cent.test','purchase',{approval:cent.quote_id,accepted_minor:0},409)
  await post('cent.test','purchase',consent(cent),409,B)
  Object.assign(facts('intro.test'),{price:100,renewal:4000})
  const intro=await post('intro.test','quote')
  assert.deepEqual([intro.contribution_minor,intro.renewal_minor],[0,4000])
  facts('intro.test').price=101
  await post('intro.test','purchase',consent(intro),409)
  for (const key of ['usd','annual','bounded','available','synced']) {
    facts('invalid.test')[key]=false
    await post('invalid.test','quote',{},409)
    facts('invalid.test')[key]=true
  }
  facts('cent.test').payment_declined=true
  assert.equal((await post('cent.test','purchase',consent(cent))).status,'payment declined')
  Object.assign(facts('cent.test'),{payment_declined:false,outcome:'failed'})
  await post('cent.test','purchase',consent(await post('cent.test','quote')))
  assert.equal(record('cent.test').ledger.filter(x=>x.refund===1).length,1)

  await click('Store A')
  await run('Create preview')
  const panel=page.getByRole('region',{name:'Domain settings'})
  const input=panel.getByLabel('Domain name')
  async function act(label) {
    const response=page.waitForResponse(r=>r.url()===url)
    await panel.getByRole('button',{name:label,exact:true}).click()
    const result=await response
    assert.equal(result.status(),200)
    return result.json()
  }
  Object.assign(facts(host),{price:7500,renewal:7500,premium:true,outcome:'unknown'})
  await input.fill('Cedar.TEST.')
  const quote=await act('Get quote')
  assert.equal(quote.hostname,host)
  await panel.getByText('OEM approval required',{exact:false}).waitFor()
  await panel.screenshot({path:'target/domain-quote.png'})
  await post(host,'purchase',consent(quote),409)
  facts(host).permission=quote.quote_id
  await act('Approve $55.00 for one year')
  assert.equal(record(host).pending,true)
  await post(host,'purchase',consent(quote),409)
  facts(host).outcome='confirmed'
  await act('Check registrar receipt')
  const entries=record(host).ledger
  assert.deepEqual(entries.filter(e=>e.gross).map(e=>[e.gross,e.oem,e.business]),[[7500,2000,5500]])
  assert.equal(entries.filter(e=>e.collected).length,1)
  await post('second.test','quote',{},409)
  console.log('Domain budget and premium approvals passed')

  const second='birch.test'
  const secondFacts=facts(second)
  Object.assign(secondFacts,{price:2000,renewal:1800,cutoff:340,debit:330})
  const birchQuote=await post(second,'quote',{},200,B)
  const concurrent=await Promise.all([1,2].map(()=>post(second,'purchase',consent(birchQuote),0,B)))
  assert.equal(concurrent.filter(x=>x.status==='confirmed').length,1)
  assert.equal(concurrent.filter(x=>x.code==='DOMAIN_CONFLICT').length,1)
  await post(second,'inspect',{},200,B)
  assert.equal(record(second,B).ledger.filter(e=>e.receipt).length,1)
  assert.equal(record(second,B).auto,true)
  const base=h=>'https://'+h+':'+new URL(site('cedar')).port
  const buyer=await context.newPage()
  async function expectSite(h,name='Cedar Candle') {
    const doc=await buyer.goto(base(h))
    assert.equal(doc.status(),200)
    await buyer.getByText(name,{exact:true}).waitFor()
    assert.equal(await buyer.locator('link[rel=canonical]').getAttribute('href'),base(h)+'/')
  }
  async function external(h,business=A) {
    const challenge=await post(h,'connect',{},200,business)
    Object.assign(zone(h),{txt:challenge.challenge,points_here:true})
    return post(h,'verify',{},200,business)
  }
  await act('Connect existing')
  await post(host,'activate',{},409)
  assert.equal((await buyer.goto(base(host))).status(),503)
  await act('Verify DNS and TLS')
  await act('Make primary')
  await expectSite(host)
  assert.equal(zone(host).mx,'mail.example.test')
  await post(host,'disconnect',{},403,A,'fixture-b')
  await post(host,'transfer',{registrar:'Test North'},403,A,'fixture-b')
  const hostile=await post(host,'connect',{},200,B)
  const legitimate=zone(host).txt
  zone(host).txt=hostile.challenge
  await post(host,'verify',{},409,B)
  zone(host).txt=legitimate
  await post(host,'activate',{},409,B)
  const www='www.cedar.test'
  const old=await post(www,'connect')
  const newer=await post(www,'connect')
  Object.assign(zone(www),{txt:old.challenge,points_here:true})
  assert.equal((await post(www,'verify')).verified,false)
  zone(www).txt=newer.challenge
  await post(www,'verify')
  await post(www,'alias')
  assert.equal(record(www).registration,null)
  const path='/cart?sku=CANDLE&quantity=1'
  await buyer.goto(base(www)+path)
  assert.equal(buyer.url(),base(host)+path)
  await buyer.getByText('Cedar Candle',{exact:true}).waitFor()
  await buyer.getByRole('button',{name:'Add to bag'}).click()
  await buyer.getByRole('button',{name:'Test checkout'}).click()
  await buyer.waitForURL(site('api')+'/fixture/checkout/cedar')

  const next='cedar-new.test'
  facts(next).https=false
  await external(next)
  await post(next,'activate',{},409)
  await expectSite(host)
  facts(next).https=true
  await post(next,'verify')
  await post(next,'activate')
  await buyer.goto(base(host)+'/checkout/return?order=test123')
  assert.equal(buyer.url(),base(next)+'/checkout/return?order=test123')
  await expectSite(next)
  await post(host,'activate')
  await expectSite(host)
  await post(next,'activate')
  await post(next,'sync')
  facts(next).tls=clock.day
  assert.equal((await post(next,'sync')).healthy,false)
  assert.equal((await buyer.goto(base(next))).status(),503)
  await buyer.goto(site('cedar'))
  await buyer.getByText('Cedar Candle',{exact:true}).waitFor()
  assert.equal(buyer.url(),site('cedar')+'/')
  await post(host,'activate')
  const other='calendar.test'
  Object.assign(facts(other),{expiry:null,cutoff:null,debit:null})
  await external(other)
  assert(record(other).alerts.some(a=>a.key==='verify dates manually'))
  Object.assign(facts(other),{expiry:2,cutoff:2,debit:2,tls:90})
  await post(other,'sync')
  await post(other,'activate')
  await expectSite(other)
  clock.day=2
  const expired=await post(other,'sync')
  assert.equal(expired.healthy,false)
  assert.equal(expired.tls_day,90)
  assert.equal((await buyer.goto(base(other))).status(),503)
  await post(other,'disconnect')
  await post(host,'activate')
  await post(www,'disconnect')
  await post(next,'disconnect')
  await act('Disconnect')
  assert.equal(record(host).managed,true)
  assert.equal((await buyer.goto(base(host))).status(),503)
  const birchClaim=await post(next,'connect',{},200,B)
  assert.equal((await post(next,'verify',{},200,B)).verified,false)
  facts(next).tls=90
  zone(next).txt=birchClaim.challenge
  await post(next,'verify',{},200,B)
  await post(next,'activate',{},200,B)
  await expectSite(next,'Birch Candle')
  await post(next,'disconnect',{},200,B)
  await buyer.goto(site('birch'))
  await buyer.getByText('Birch Candle',{exact:true}).waitFor()
  console.log('Ownership, canonical switch, fallback, DNS reassignment and alias checks passed')

  const sync=async day=>{
    clock.day=day
    await post(host,'sync')
    await post(host,'sync')
    await post(second,'sync',{},200,B)
  }
  const f=facts(host)
  f.synced=false
  await sync(265)
  assert(record(host).alerts.some(a=>a.key==='stale sync' && !a.resolved))
  f.synced=true
  // Drive one synthetic day at a time. Replay provider events on each day.
  for (let day=266;day<=319;day++) await sync(day)
  const warnings=record(host).alerts.filter(a=>!a.resolved)
  for (const reason of ['owner consent required','controlled renewal required',
    'renewal 60 days','renewal 30 days','renewal 14 days','renewal 7 days']) {
    assert.equal(warnings.filter(a=>a.key===reason).length,1,reason)
  }
  assert.equal(domains.queue().find(item=>item.host===host && item.business===A).due,326)
  const queue=domains.queue()
  assert.deepEqual(queue.map(row=>row.due),[326,330])
  assert(warnings.every(a=>a.recipients.includes('owner') && a.recipients.includes('OEM')))
  const operator=await context.newPage()
  const script=buildSync({stdin:{contents:`
    import {createRoot} from 'react-dom/client'
    import {DomainQueue} from './DomainQueue'
    createRoot(document.body).render(<DomainQueue rows={${JSON.stringify(queue)}} day={319}/>)
  `,resolveDir:join(import.meta.dirname,'../src'),loader:'tsx'},jsx:'automatic',
    define:{'process.env.NODE_ENV':'"production"'},bundle:true,write:false}).outputFiles[0].text
  await operator.addScriptTag({content:script})
  await operator.getByText('$93.00',{exact:true}).waitFor()
  await operator.getByText('$38.00',{exact:true}).waitFor()
  await operator.getByText('$55.00',{exact:true}).waitFor()
  await operator.locator('main').screenshot({path:'target/renewal-queue.png'})
  await operator.close()
  f.ack=true
  await sync(320)
  assert(record(host).alerts.every(a=>a.acknowledged))
  const renewal=await post(host,'renew_quote')
  await post(host,'renew',consent(quote),409)
  await post(host,'renew',consent(renewal),409)
  f.permission=renewal.quote_id
  f.renewal=7600
  await post(host,'renew',consent(renewal),409)
  const fresh=await post(host,'renew_quote')
  f.permission=fresh.quote_id
  f.payment_declined=true
  assert.equal((await post(host,'renew',consent(fresh))).status,'payment declined')
  f.payment_declined=false
  const approved=await post(host,'renew_quote')
  f.permission=approved.quote_id
  const results=await Promise.all([1,2].map(()=>post(host,'renew',consent(approved),0)))
  assert.equal(results.filter(r=>r.status==='reconciliation required').length,1)
  assert.equal(results.filter(r=>r.code==='DOMAIN_CONFLICT').length,1)
  assert.equal((await post(host,'reconcile')).expiry_day,366)
  Object.assign(f,{expiry:731,debit:701,cutoff:691})
  assert.equal((await post(host,'reconcile')).expiry_day,731)
  await post(host,'reconcile',{},409)
  assert.deepEqual(record(host).ledger.filter(e=>e.gross).map(e=>e.business),[5500,5600])
  assert.equal(record(host).alerts.filter(a=>!a.resolved).length,0)
  await act('View status')
  await panel.getByLabel('Destination registrar').selectOption({label:'Test South'})
  await act('Request transfer')
  f.transfer='failed'
  await sync(321)
  assert.equal(record(host).transfer,'failed')
  assert(domains.queue().some(d=>d.transfer==='failed' && d.due===691))
  f.transfer='confirmed'
  await sync(322)
  assert.equal(record(host).transfer,'complete')
  assert.equal(record(host).managed,false)
  assert.equal(domains.transfers.size,1)
  Object.assign(secondFacts,{expiry:731,cutoff:705,debit:695})
  clock.day=330
  for (let i=0;i<2;i++) await post(second,'sync',{},200,B)
  assert.equal(record(second,B).ledger.filter(e=>e.receipt).length,2)
  assert.equal(record(second,B).paid_until,731)
  await post(second,'transfer',{registrar:'Test North'},200,B)
  secondFacts.transfer='confirmed'
  await post(second,'sync',{},200,B)
  assert.equal(record(second,B).managed,false)
  await post(host,'renew_quote',{},409)
  assert.equal(record(host).paid_until,731)
  assert(!JSON.stringify(domains.queue()).includes('transfer_request'))
  assert(!domains.queue().some(d=>d.host===host && d.business===A))
  console.log('Renewal, payment reconciliation, transfer and deadline checks passed')
  writeFileSync('target/domains.json',JSON.stringify({events,queue,ledger:record(host).ledger,alerts:record(host).alerts,birch:record(second,B).ledger},null,2)+'\n')
}
