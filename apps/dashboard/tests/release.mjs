import assert from 'node:assert/strict'
import {execFileSync} from 'node:child_process'
import {join} from 'node:path'
import {readFileSync,writeFileSync} from 'node:fs'
import {randomUUID} from 'node:crypto'
import {controller,digest,headerPolicy,stages} from '../../../infra/storefront/local-release.mjs'
import {compile,local,scan} from './preview-provider.mjs'

function headerBranch(root,record) {
  const repo = join(root,record.repo_id)
  const git = (...args) => execFileSync('git',args,{cwd:repo,env:local,encoding:'utf8'}).trim()
  assert.equal(git('rev-parse','HEAD'),record.commit)
  git('switch','-qc','design/cedar-header')
  const header = {style:'botanical',link:'Shop candles'}
  writeFileSync(join(repo,'header.json'),JSON.stringify(header)+'\n')
  git('add','--','header.json')
  git('-c','user.name=OEM fixture','-c','user.email=preview@example.invalid',
    'commit','-qm','Add cedar tree and shop link to the header')
  const commit = git('rev-parse','HEAD')
  const paths = git('diff','--no-renames','--name-only',record.commit,commit).split('\n')
  assert.equal(git('status','--porcelain'),'')
  assert.match(git('ls-tree','HEAD','header.json'),/^100644 blob /)
  headerPolicy(paths,JSON.parse(git('show','HEAD:header.json')))
  for (const path of ['.github/workflows/release.yml','api/src/main.rs','.env','build.mjs','main.tsx','public.json']) {
    assert.throws(() => headerPolicy([...paths,path],header),/only header/)
  }
  assert.throws(() => headerPolicy(paths,{...header,token:'example'}),/unrecognized/)
  assert.throws(() => headerPolicy(paths,{...header,link:'<script>'}),/invalid header/)
  for (const path of git('ls-files').split('\n')) scan(git('show','HEAD:'+path))
  const inputs = JSON.parse(git('show','HEAD:public.json'))
  const {assets} = compile(repo,'cedar',inputs)
  return {commit,assets}
}

export async function smoke(context,target,alias,changed,capture) {
  const page = await context.newPage()
  try {
    await page.setViewportSize({width:375,height:812})
    const errors = []
    page.on('pageerror',e => errors.push(e.message))
    const response = page.waitForResponse(res => res.url().startsWith(target.api + '/v1/storefront/product?'))
    const documentResponse = await page.goto(target.url)
    const product = await response
    assert.equal(product.status(),200)
    assert.equal((await product.json()).name,alias === 'cedar' ? 'Cedar Candle' : 'Birch Candle')
    const csp = documentResponse.headers()['content-security-policy'].split('; ')
    assert(csp.includes('connect-src '+target.api) && csp.includes("script-src 'self'"))
    assert.equal(await page.title(),alias === 'cedar' ? 'Cedar Studio' : 'Birch House')
    assert(await page.locator('meta[name=description]').getAttribute('content'))
    assert.equal(await page.locator('meta[name=robots]').getAttribute('content'),'noindex')
    await page.getByText(alias === 'cedar' ? 'In stock' : 'Out of stock',{exact:true}).waitFor()
    assert.equal(await page.locator('header a').innerText(),changed ? (typeof changed==='string' ? changed+' ↓' : 'Shop candles ↓') : 'Collection ↓')
    assert.equal(await page.locator('header svg').count(),changed ? 1 : 0)
    assert(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth))
    if (capture) await page.screenshot({path:'target/'+capture+'.png',fullPage:true})
    await page.keyboard.press('Tab')
    await page.keyboard.press('Enter')
    assert.equal(await page.evaluate(() => document.activeElement.id),'product')
    assert.deepEqual(errors,[])
    return {request:product.headers()['x-request-id'],header:true,mobile:true,keyboard:true,metadata:true,csp:true}
  } finally { await page.close() }
}

export async function checkout(context,target,lab) {
  const page = await context.newPage()
  const click = name => page.getByRole('button',{name,exact:true}).click()
  try {
    await page.goto(target.url)
    await click('Add to bag')
    for (const fault of ['foreign','stale','offline']) {
      lab.fault = fault
      await click('Test checkout')
      await page.getByRole('alert').waitFor()
      assert.equal(page.url(),target.url+'/')
      assert(await page.getByRole('button',{name:'Test checkout'}).isDisabled())
      assert(await page.getByText(/In your bag/).isVisible())
      lab.fault = null
      await click('Check availability')
      await page.getByRole('button',{name:'Test checkout',disabled:false}).waitFor()
    }
    const pending = page.waitForResponse(r => r.url() === target.api+'/fixture/review')
    await click('Test checkout')
    const response = await pending
    assert.equal(response.status(),200)
    await page.waitForURL(target.api+'/fixture/checkout/cedar')
    await page.getByText(/Test checkout/).waitFor()
    return response.headers()['x-request-id']
  } finally { lab.fault=null; await page.close() }
}

export async function exerciseRelease({root,context,files,site,lab,bindings,cedar,birch}) {
  const audit = 'target/release-'+randomUUID()+'.jsonl'
  function store(record,alias) {
    return controller({record,alias,site,files,bindings,audit,actor:'local-release-operator'})
  }
  const a = store(cedar,'cedar'), b = store(birch,'birch')
  function candidate(record,assets,commit) {
    for (const bytes of assets.values()) scan(bytes)
    return {...record,commit,assets,digest:digest(assets),checks:{source:true,build:true,scan:true}}
  }
  async function seed(control,record,alias) {
    const initial = control.register(candidate(record,files.get(site(alias)),record.commit))
    for (const stage of stages) {
      await control.promote(initial,stage,target => smoke(context,target,alias,false,
        stage === 'simulation' ? alias+'-before' : null))
    }
    return initial
  }
  const prior = await seed(a,cedar,'cedar')
  await seed(b,birch,'birch')
  function snapshot() {
    return stages.map((stage,i) => {
      const url = site(i ? 'birch-'+stage : 'birch')
      return {url,api:bindings.get(url),digest:digest(files.get(url)),active:b.active(stage).id}
    })
  }
  const before = snapshot()
  const {commit,assets} = headerBranch(root,cedar)
  const next = candidate(cedar,assets,commit)
  assert.notEqual(next.digest,prior.digest)
  assert.throws(() => b.register(next),/business mismatch/)
  assert.throws(() => a.register({...next,repo_id:birch.repo_id}),/repository mismatch/)
  assert.throws(() => a.register({...next,digest:prior.digest}),/digest mismatch/)
  assert.throws(() => a.register({...next,checks:{...next.checks,scan:false}}),/scan failed/)
  const release = a.register(next)
  await assert.rejects(a.promote(release,'simulation',()=>{}),/previous stage/)
  await assert.rejects(b.promote(release,'preview',()=>{}),/unknown release/)
  assert.equal(a.active('simulation'),prior)
  await assert.rejects(a.promote(release,'preview',async () => {
    assert.equal(a.active('preview'),prior)
    await assert.rejects(a.promote(release,'staging',()=>{}),/already running/)
    throw Error('forced smoke failure')
  }),/forced smoke failure/)
  assert.equal(digest(files.get(site('cedar'))),prior.digest)
  assert.deepEqual(snapshot(),before)
  for (const stage of stages) {
    await a.promote(release,stage,async target => {
      const verified = await smoke(context,target,'cedar',true,'cedar-'+stage)
      const review = await checkout(context,target,lab)
      assert(review)
      return {...verified,checkout_fixture:review}
    })
    assert.deepEqual(snapshot(),before)
    if (stage !== 'simulation') assert.equal(a.active('simulation'),prior)
  }
  for (const route of before) await smoke(context,route,'birch',false)
  assert.deepEqual(snapshot(),before)
  // Restore the previous artifact through the same ordered promotion checks.
  for (const stage of stages) {
    await a.promote(prior,stage,target => smoke(context,target,'cedar',false))
    assert.deepEqual(snapshot(),before)
  }
  assert.equal(digest(files.get(site('cedar-simulation'))),prior.digest)
  const records = readFileSync(audit,'utf8').trim().split('\n').map(line => JSON.parse(line))
  assert.equal(records.filter(e => e.action==='activate' && e.release.id===release.id).length,3)
  writeFileSync('target/tb-06-3.json',JSON.stringify({records,birchBefore:before,birchAfter:snapshot()},null,2)+'\n')
  console.log('Cedar promoted and restored. Birch unchanged.',commit,release.digest)
}
