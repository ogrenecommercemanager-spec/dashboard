import assert from 'node:assert/strict'
import {execFileSync} from 'node:child_process'
import {randomUUID} from 'node:crypto'
import {readFileSync,writeFileSync} from 'node:fs'
import {join} from 'node:path'
import {controller,digest,headerPolicy,stages} from '../../../infra/storefront/local-release.mjs'
import {compile,local,scan} from './preview-provider.mjs'
import {smoke,checkout} from './release.mjs'

function source(root,record,alias) {
  const repo=join(root,record.repo_id)
  const git=(...args)=>execFileSync('git',args,{cwd:repo,env:local,encoding:'utf8'}).trim()
  const inputs=JSON.parse(git('show','HEAD:public.json'))
  let builds=0
  function commit(path,body,branch,parent) {
    git('switch','-qc',branch,parent)
    writeFileSync(join(repo,path),body)
    git('add','--',path)
    git('-c','user.name=Test operator','-c','user.email=operator@example.invalid','commit','-qm',branch)
    assert.equal(git('diff','--name-only',parent,'HEAD'),path)
    assert.equal(git('status','--porcelain'),'')
    for (const name of git('ls-files').split('\n')) scan(git('show','HEAD:'+name))
    return git('rev-parse','HEAD')
  }
  function build() {
    builds++
    return compile(repo,alias,inputs).assets
  }
  function customize(link,branch,parent) {
    const header={style:'botanical',link}
    headerPolicy(['header.json'],header)
    const id=commit('header.json',JSON.stringify(header)+'\n',branch,parent)
    return {commit:id,assets:build()}
  }
  function fail(parent) {
    const id=commit('header.json','{invalid json','test/broken',parent)
    assert.throws(build,e=>e.status!==0 && /vite-json|header\.json/i.test(e.stderr?.toString()))
    return id
  }
  function patch(parent) {
    const before=git('show',parent+':header.json')
    const body="export const label = (ref: string) => '••••-' + ref.slice(-2)\n"
    const id=commit('receipt-label.ts',body,'review/receipt-mask',parent)
    assert.equal(git('show','HEAD:header.json'),before)
    assert.equal(git('show','HEAD:receipt-label.ts'),body.trim())
    return {commit:id,assets:build()}
  }
  return {customize,fail,patch,count:()=>builds}
}

export async function exerciseRecovery({recovery,root,context,files,site,lab,bindings,page,upstream,run,click,cedar,birch}) {
  const audit='target/recovery-'+randomUUID()+'.jsonl'
  const endpoint=upstream+'/v1/storefronts/recovery'
  const controls=page.getByRole('region',{name:'Release recovery'})
  const report=[]
  function setup(record,alias,owner) {
    const actor='owner-'+owner
    const control=controller({record,alias,site,files,bindings,audit,actor})
    const code=source(root,record,alias)
    const labels=new Map()
    const live=site(alias+'-simulation')
    const snapshot=()=>stages.map((stage,i)=>{
      const url=site(i ? alias+'-'+stage : alias)
      return {url,api:bindings.get(url),digest:digest(files.get(url)),release:control.active(stage).id}
    })
    function candidate({commit,assets},version=record.starter_version) {
      for (const data of assets.values()) scan(data)
      return {...record,commit,assets,digest:digest(assets),starter_version:version,
        checks:{source:true,build:true,scan:true}}
    }
    async function verify(target,release) {
      const checks=await smoke(context,target,alias,labels.get(release.id))
      if (target.stage==='simulation') {
        if (alias==='cedar') {
          checks.checkout=await checkout(context,target,lab)
          assert(checks.checkout)
        } else {
          const out=await context.newPage()
          try {
            await out.goto(target.url)
            await out.getByText('Out of stock',{exact:true}).waitFor()
            assert.equal(await out.getByRole('button',{name:/Add to bag|checkout/i}).count(),0)
            checks.checkout='out-of-stock checkout blocked'
          } finally {await out.close()}
        }
      }
      return checks
    }
    async function promote(input,label) {
      const release=control.register(input)
      labels.set(release.id,label)
      for (const stage of stages) await control.promote(release,stage,verify)
      return release
    }
    recovery.set(record.business_id,{control,actor,repo:record.repo_id,verify})
    return {alias,owner,control,code,candidate,promote,snapshot,live,record,verify}
  }
  const a=setup(cedar,'cedar','a'),b=setup(birch,'birch','b')
  for (const shop of [a,b]) {
    const initial=shop.candidate({commit:shop.record.commit,assets:files.get(site(shop.alias))})
    await shop.promote(initial,false)
    shop.label=shop===a?'Shop candles':'Browse Birch'
    shop.healthy=await shop.promote(shop.candidate(shop.code.customize(shop.label,'design/header',initial.commit)),shop.label)
  }
  async function rejected(shop,expected,request,token) {
    const response=await context.request.post(endpoint,{headers:{'X-Business-Id':shop.record.business_id,
      ...(token?{Authorization:'Bearer fixture-'+token}:{})},data:request})
    assert.equal(response.status(),expected)
  }
  async function checkStatus(expected) {
    const result=page.waitForResponse(r=>r.url()===endpoint && r.request().method()==='GET')
    await controls.getByRole('button',{name:'Check release health'}).click()
    const view=await (await result).json()
    assert.equal(view.status,expected)
    return view
  }
  for (const [shop,other] of [[a,b],[b,a]]) {
    const {alias,code,control,healthy,live}=shop
    const untouched=other.snapshot(),before=shop.snapshot()
    control.buildFailure(code.fail(healthy.commit))
    assert.deepEqual(shop.snapshot(),before)
    assert.deepEqual(other.snapshot(),untouched)
    const newest=await shop.promote(shop.candidate(code.customize('Featured','design/featured',healthy.commit)),'Featured')
    // A post-activation failure, distinct from a build or preview rejection.
    files.delete(live)
    bindings.delete(live)
    const probe=await context.newPage()
    assert.equal((await probe.goto(live)).status(),503)
    await probe.close()
    control.healthFailure(newest.id)
    const failedAt=performance.now()
    const request={current_id:newest.id,restore_id:healthy.id}
    await rejected(shop,401,request)
    await rejected(shop,403,request,other.owner)
    await rejected(shop,409,{...request,restore_id:other.healthy.id},shop.owner)
    await rejected(shop,409,{...request,current_id:healthy.id},shop.owner)
    assert.equal(control.active('simulation'),newest)
    await click('Store '+shop.owner.toUpperCase())
    await run('Create preview')
    const view=await checkStatus('unhealthy')
    assert.equal(view.restore_id,healthy.id)
    const restore=controls.getByRole('button',{name:'Restore last healthy release'})
    await restore.waitFor()
    await controls.screenshot({path:'target/'+alias+'-failed.png'})
    const builds=code.count()
    const result=page.waitForResponse(r=>r.url()===endpoint && r.request().method()==='POST')
    const start=performance.now()
    await restore.click()
    const response=await result
    assert.equal(response.status(),200)
    const restored=await response.json()
    await controls.getByText('Restored and verified the previous release.').waitFor()
    const elapsed=Math.ceil(performance.now()-start)
    const outage=Math.ceil(performance.now()-failedAt)
    assert.equal(restored.current_id,healthy.id)
    assert.equal(restored.digest,healthy.digest)
    assert.equal(code.count(),builds)
    assert.deepEqual(shop.snapshot().at(-1),before.at(-1))
    assert.deepEqual(other.snapshot(),untouched)
    await rejected(shop,409,request,shop.owner)
    await controls.screenshot({path:'target/'+alias+'-restored.png'})
    report.push({alias,failed:newest.id,restored:healthy.id,request:response.headers()['x-request-id'],
      click_ms:elapsed,outage_ms:outage,otherBefore:untouched,otherAfter:other.snapshot()})
    console.log(alias,'restored without build',elapsed,'ms')
  }

  const reference=async (url,expected)=>{
    const tab=await context.newPage()
    try {
      await tab.goto(url)
      await tab.getByRole('button',{name:'Add to bag'}).click()
      assert.equal(await tab.locator('[data-reference]').textContent(),expected)
      assert.equal(await tab.locator('header a').innerText(),'Shop candles ↓')
    } finally {await tab.close()}
  }
  const stable=b.snapshot()
  await reference(a.live,'DEMO-7421')
  const affected=a.control.advisory({version:'06.3',issue:'synthetic receipt display',deferred:true})
  assert(affected.includes(a.healthy.id))
  await assert.rejects(a.control.promote(a.healthy,'preview',a.verify),/unsafe release/)
  const patch=a.candidate(a.code.patch(a.healthy.commit),'06.3.1')
  assert.throws(()=>a.control.register(patch),/unapproved upgrade/)
  const approval={version:patch.starter_version,commit:patch.commit,digest:patch.digest,reviewed:true,optedIn:true}
  assert.throws(()=>a.control.approvePatch({...approval,optedIn:false,regressionPassed:true}),/review required/)
  assert.throws(()=>a.control.approvePatch({...approval,regressionPassed:false}),/review required/)
  assert.throws(()=>a.control.approvePatch({...approval,digest:a.healthy.digest,regressionPassed:true}),
    /cannot relabel unsafe artifact/)
  // Exercise the patched bundle on the isolated preview before approving its hash.
  const preview=site('cedar'), previous=files.get(preview)
  files.set(preview,patch.assets)
  try { await reference(preview,'••••-21') } finally { files.set(preview,previous) }
  a.control.approvePatch({...approval,regressionPassed:true})
  const upgraded=await a.promote(patch,a.label)
  await reference(a.live,'••••-21')
  assert.equal(a.control.status().restore_id,'')
  assert.deepEqual(b.snapshot(),stable)
  const patchedSnapshot=a.snapshot()
  a.control.healthFailure(upgraded.id)
  assert.equal(a.control.status().status,'maintenance')
  await click('Store A')
  await run('Create preview')
  await checkStatus('maintenance')
  await controls.getByText('Maintenance',{exact:true}).waitFor()
  assert.equal(await controls.getByRole('button',{name:'Restore last healthy release'}).count(),0)
  await controls.screenshot({path:'target/maintenance.png'})
  assert.equal(files.has(a.live),false)
  await rejected(a,409,{current_id:upgraded.id,restore_id:a.healthy.id},a.owner)
  const check=await context.newPage()
  assert.equal((await check.goto(a.live)).status(),503)
  await check.close()
  assert.deepEqual(b.snapshot(),stable)
  const records=readFileSync(audit,'utf8').trim().split('\n').map(line=>JSON.parse(line))
  assert.deepEqual(records.filter(r=>r.action==='restore').map(r=>r.request_id),report.map(r=>r.request))
  writeFileSync('target/tb-06-5.json',JSON.stringify({report,records,affected,patchedSnapshot,
    unaffected:stable,maintenance:a.control.status()},null,2)+'\n')
  console.log('Cedar patch verified, Birch unchanged, unsafe fallback blocked.')
}
