import {createServer} from 'node:http'
import {mkdtempSync,rmSync,readdirSync} from 'node:fs'
import {join} from 'node:path'
import {tmpdir} from 'node:os'
import {once} from 'node:events'
import assert from 'node:assert/strict'
import {buildSync} from 'esbuild'
import {prepare} from './preview-provider.mjs'

const A='10000000-0000-4000-8000-000000000001'
const B='10000000-0000-4000-8000-000000000002'
export async function provision({browser,site,shop,files,upstream,lab,bindings,domains}) {
  const root = mkdtempSync(join(tmpdir(),'oem-private-'))
  const jobs = []
  const recovery = process.argv[5]==='recovery' ? new Map() : null
  let notify, release
  const started = new Promise(resolve => { notify = resolve })
  const gate = new Promise(resolve => { release = resolve })
  const adapter = createServer(async (req,res) => {
    if (req.method !== 'POST' || !(req.url === '/build' || (recovery && req.url==='/recovery') || (domains && ['/facts','/publish'].includes(req.url))) ||
        req.headers.authorization !== 'Bearer ' + process.env.PREVIEW_SESSION)
      return res.writeHead(403).end()
    try {
      const chunks = []
      for await (const c of req) chunks.push(c)
      const record = JSON.parse(Buffer.concat(chunks))
      if (req.url === '/recovery') {
        const operator = recovery.get(record.business)
        if (!operator || operator.repo !== record.repo || operator.actor !== record.actor)
          return res.writeHead(403).end()
        const {control,verify} = operator
        if (record.request) {
          try { await control.restore(record.request,verify,record.request_id) }
          catch (error) {
            if (error.message==='recovery conflict') return res.writeHead(409).end()
            throw error
          }
        }
        return res.writeHead(200,{'Content-Type':'application/json'}).end(JSON.stringify(control.status()))
      }
      if (req.url !== '/build') {
        const data = domains.observe(req.url,record)
        return res.writeHead(200,{'Content-Type':'application/json'}).end(JSON.stringify(data))
      }
      const first = jobs.length === 0
      jobs.push(record)
      if (first) { notify(); await gate }
      const result = prepare({root,shop,site,files},record,first)
      Object.assign(record,result)
      console.log(JSON.stringify(record))
      res.writeHead(result.ready ? 201 : 503).end()
    } catch (e) {
      console.error(e)
      res.writeHead(500).end()
    }
  })
  adapter.listen(0,'127.0.0.1')
  await once(adapter,'listening')
  console.log(JSON.stringify([Number(new URL(site('api')).port),adapter.address().port]))
  try {
    const context = await browser.newContext({ignoreHTTPSErrors:true})
    context.setDefaultTimeout(15000)
    const page = await context.newPage()
    const endpoint = upstream + '/v1/storefronts'
    async function post(token,business,status) {
      const headers = {'X-Business-Id':business}
      if (token) headers.Authorization = 'Bearer ' + token
      const result = await context.request.post(endpoint,{headers})
      assert.equal(result.status(),status)
      return result.json()
    }
    await post(null,A,401)
    await post('fixture-a',B,403)
    await post('fixture-b',A,403)
    assert.equal(jobs.length,0)
    // Exercise the dashboard's actual Catalog panel, without a dev server.
    const js = buildSync({stdin:{contents:`
      import {createRoot} from 'react-dom/client'
      import {Catalog} from './Catalog'
      createRoot(document.getElementById('root')).render(<Catalog localPreviews/>)
    `,resolveDir:join(import.meta.dirname,'../src'),loader:'tsx'},
      define:{'process.env.NODE_ENV':'"production"'},
      jsx:'automatic',bundle:true,write:false}).outputFiles[0].text
    await page.route(upstream + '/',route => route.fulfill({contentType:'text/html',
      body:'<main id="root"></main><script src="/panel.js"></script>'}))
    await page.route(upstream + '/panel.js',route => route.fulfill({contentType:'text/javascript',body:js}))
    await page.goto(upstream)
    const click = name => page.getByRole('button',{name,exact:true}).click()
    async function run(label) {
      const pending = page.waitForResponse(r => r.url() === endpoint)
      await click(label)
      const response = await pending
      assert.equal(response.status(),200)
      const record = await response.json()
      console.log('provision',response.headers()['x-request-id'],record.status,record.repo_id)
      return record
    }
    await click('Store A')
    const first = run('Create preview')
    await Promise.race([started,first.then(() => assert.fail('provider was not invoked'))])
    const concurrent = await post('fixture-a',A,200)
    assert.equal(concurrent.status,'pending')
    assert.equal(jobs.length,1)
    release()
    const failed = await first
    assert.equal(failed.status,'failed')
    assert.equal(failed.repo_id,concurrent.repo_id)
    assert.equal(files.size,0)
    const cedar = await run('Retry build')
    assert.equal(cedar.status,'ready')
    assert.equal(cedar.repo_id,failed.repo_id)
    assert.equal(jobs[0].commit,jobs[1].commit)
    assert.deepEqual(await run('Check preview'),cedar)
    assert.equal(jobs.length,2)
    async function open(alias,product) {
      const [preview] = await Promise.all([context.waitForEvent('page'),
        page.getByRole('link',{name:'Open preview'}).click()])
      await preview.getByText(product,{exact:true}).waitFor()
      const doc = await preview.reload()
      assert.equal(doc.headers()['cache-control'],'no-store')
      assert.equal(doc.headers()['content-security-policy'].split('; ').find(rule => rule.startsWith('connect-src')), 'connect-src ' + site('api'))
      await preview.getByText(product,{exact:true}).waitFor()
      assert.equal(preview.url(),site(alias) + '/')
      assert.equal(await preview.locator('meta[name=robots]').getAttribute('content'),'noindex')
      assert.equal(await preview.evaluate(() => window.opener === null),true)
      const probe = await context.newPage()
      for (const path of ['/.git/config','/public.json','/v1/orders']) {
        assert.equal((await probe.goto(site(alias) + path)).status(),404)
      }
      await probe.close()
      assert(await preview.evaluate(async () => {
        try { await fetch('/.git/config'); return false } catch { return true }
      }))
      return preview
    }
    const left = await open('cedar','Cedar Candle')
    await left.evaluate(() => {document.cookie='preview=cedar; Secure; SameSite=Strict'; localStorage.setItem('test','cedar')})
    await click('Store B')
    const birch = await run('Create preview')
    assert.equal(birch.status,'ready')
    assert.notEqual(cedar.repo_id,birch.repo_id)
    assert.equal(jobs.length,3)
    assert.equal(readdirSync(root).length,2)
    const right = await open('birch','Birch Candle')
    assert.equal(await right.evaluate(() => document.cookie || localStorage.getItem('test')),null)
    await left.reload()
    await left.getByText('Cedar Candle',{exact:true}).waitFor()
    assert.equal(await left.evaluate(() => localStorage.getItem('test')),'cedar')
    await page.getByRole('region',{name:'Storefront'}).screenshot({path:'target/provision.png'})
    console.log('Two repositories, three attempts, one injected failure. Both previews passed.')
    if (recovery) {
      const {exerciseRecovery} = await import('./recovery.mjs')
      await exerciseRecovery({recovery,root,context,files,site,lab,bindings,page,upstream,run,click,
        cedar:jobs[1],birch:jobs[2]})
    } else if (domains) {
      const {exerciseDomains} = await import('./domains.mjs')
      await exerciseDomains({context,page,domains,site,upstream,click,run})
    } else if (lab) {
      const {exerciseRelease} = await import('./release.mjs')
      await exerciseRelease({root,context,files,site,lab,bindings,cedar:jobs[1],birch:jobs[2]})
    }
  } finally {
    release()
    adapter.close()
    adapter.closeAllConnections()
    rmSync(root,{recursive:true,force:true})
  }
}
