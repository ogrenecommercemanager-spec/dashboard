// Local SQLx fixture only. The browser sees a single HTTPS API origin.
import {chromium} from 'playwright'
import assert from 'node:assert/strict'
import {createServer} from 'node:https'
import {createHash} from 'node:crypto'
import {execFileSync} from 'node:child_process'
import {mkdtempSync, readFileSync, readdirSync, rmSync} from 'node:fs'
import {tmpdir} from 'node:os'
import {join, resolve, extname} from 'node:path'
import {once} from 'node:events'

const [, , upstream, starter] = process.argv
const routing = upstream === 'drill' ? (await import('./routing.mjs')).router() : null
const provisioning = process.argv[4] === 'provision'
const shop = resolve(starter, 'shop')
assert.deepEqual(readFileSync(join(shop,'storefront.generated.ts')),
  readFileSync('../packages/contracts/storefront.generated.ts'))
const fixtures = [
  ['cedar','Cedar Studio','CANDLE','Cedar Candle','$18.00','In stock'],
  ['birch','Birch House','BIRCH','Birch Candle','$22.00','Out of stock'],
]
const temp = mkdtempSync(join(tmpdir(),'oem-tls-'))
function certificate() {
  try {
    execFileSync('openssl',['req','-x509','-newkey','rsa:2048','-nodes','-days','1',
      '-subj','/CN=api.localhost','-keyout','key','-out','cert'],{cwd:temp,stdio:'pipe'})
    return {key:readFileSync(join(temp,'key')), cert:readFileSync(join(temp,'cert'))}
  } finally { rmSync(temp,{recursive:true,force:true}) }
}
const files = new Map()
const bindings = new Map()
const domains = process.argv[5] === 'domains' ? (await import('./registrar.mjs')).registrar() : null
const lab = ['release','recovery'].includes(process.argv[5]) || domains ? {fault:null} : null
let offline = false
const server = createServer(certificate(), async (req,res) => {
  const origin = 'https://' + req.headers.host
  const url = new URL(req.url,origin)
  const deny = () => res.writeHead(404).end()
  if (url.origin !== origin) return deny()
  if (domains && url.hostname.endsWith('.test')) {
    if (!domains.route({origin,url,files,site,bindings,res})) return
  }
  if (routing && origin === api && req.method === 'POST' && req.url === '/v1/orders') {
    return routing.receive(req,res)
  }
  if (lab && [...bindings.values()].includes(origin) && url.pathname.startsWith('/fixture/')) {
    const {checkout} = await import('./checkout-fixture.mjs')
    return checkout({req,res,origin,url,bindings,upstream,fault:lab.fault})
  }
  if (req.method !== 'GET') return deny()
  res.setHeader('Cache-Control','no-store')
  if (origin === api || [...bindings.values()].includes(origin)) {
    if ((bindings.get(req.headers.origin) ?? api) !== origin) return deny()
    if (!files.has(req.headers.origin) || url.pathname !== '/v1/storefront/product') return deny()
    res.setHeader('Access-Control-Allow-Origin',req.headers.origin)
    if (offline === 'stall') return
    if (offline) return res.writeHead(503).end()
    try {
      const path = url.pathname + url.search
      const r = routing ? await routing.forward(path) : await fetch(upstream + path,{redirect:'error'})
      if (r.status === 503) return res.writeHead(503).end()
      res.writeHead(r.status,{'Content-Type':'application/json','X-Request-Id':r.headers.get('x-request-id')})
      res.end(Buffer.from(await r.arrayBuffer()))
    } catch { res.end() }
    return
  }
  const path = (url.pathname === '/' || (domains && url.hostname.endsWith('.test') && ['/cart','/checkout/return'].includes(url.pathname))) ? 'index.html' : url.pathname.slice(1)
  if (process.argv[5] === 'recovery' && !files.has(origin) &&
      [site('cedar-simulation'),site('birch-simulation')].includes(origin))
    return res.writeHead(503,{'Content-Type':'text/plain'}).end('Temporary maintenance')
  const body = files.get(origin)?.get(path)
  if (!body) return deny()
  res.setHeader('Content-Security-Policy',`default-src 'none'; script-src 'self'; style-src 'self'; img-src 'self'; connect-src ${bindings.get(origin) ?? api}; frame-ancestors 'none'; base-uri 'none'`)
  res.setHeader('Content-Type',({'.html':'text/html','.css':'text/css','.js':'text/javascript','.svg':'image/svg+xml'})[extname(path)])
  res.end(body)
})
server.listen(0,'127.0.0.1')
await once(server,'listening')
const site = alias => `https://${alias}.localhost:${server.address().port}`
const api = site('api')
let browser
try {
  for (const [alias] of provisioning ? [] : fixtures) {
    execFileSync(process.execPath,['build.mjs'],{cwd:shop,stdio:'inherit',
      env:{PATH:process.env.PATH,PUBLIC_API_BASE_URL:api,PUBLIC_SITE:site(alias),PUBLIC_STORE:alias}})
    const dir = join(shop,'dist',alias)
    const assets = new Map()
    const hash = createHash('sha256')
    for (const name of readdirSync(dir,{recursive:true}).sort()) {
      if (!extname(name)) continue
      const body = readFileSync(join(dir,name))
      const source = body.toString()
      assert(!/sk_(live|test)_|postgres(ql)?:\/\/|Bearer |PRIVATE KEY|X-Business-Id|\/v1\/products|127\.0\.0\.1/i.test(source),name)
      assert(!source.includes(alias === 'cedar' ? 'Birch House' : 'Cedar Studio'),name)
      hash.update(name).update(body)
      assets.set(name,body)
    }
    files.set(site(alias),assets)
    console.log(alias,hash.digest('hex'))
  }
  browser = await chromium.launch(domains ? {args:['--host-resolver-rules=MAP *.test 127.0.0.1','--no-proxy-server']} : {})
  if (routing) {
    const {exercise} = await import('./drill.mjs')
    await exercise({routing,browser,site,shop,fixtures})
  } else if (provisioning) {
    const {provision} = await import('./provision.mjs')
    await provision({browser,site,shop,files,upstream,lab,bindings,domains})
  } else await baseline()
  async function baseline() {
    const page = await browser.newPage({ignoreHTTPSErrors:true})
    page.setDefaultTimeout(6000)
    const errors = []
    page.on('pageerror',e => errors.push(e.message))
    page.on('request',r => {
      if (![api,new URL(page.url()).origin].includes(new URL(r.url()).origin) && !r.isNavigationRequest())
        errors.push(r.url())
      if (r.headers().authorization || r.headers()['x-business-id']) errors.push('private headers')
    })
    for (const [alias,title,sku,name,price,badge] of fixtures) {
      for (const width of [1280,375]) {
        await page.setViewportSize({width,height:820})
        const pending = page.waitForResponse(r => r.url() === api + '/v1/storefront/product?store=' + alias + '&sku=' + sku)
        const doc = await page.goto(site(alias))
        assert(doc.headers()['content-security-policy'].includes('connect-src ' + api))
        const response = await pending
        console.log(alias,width,response.headers()['x-request-id'])
        assert.deepEqual(await response.json(),{sku,name,currency:'USD',unit_price_minor:alias==='cedar'?1800:2200,in_stock:alias==='cedar'})
        await page.getByText(badge,{exact:true}).waitFor()
        assert.equal(await page.title(),title)
        assert.equal(await page.locator('h1').innerText(),name)
        assert.equal(await page.locator('strong').innerText(),price)
        assert(await page.locator('meta[name=description]').getAttribute('content'))
        assert(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth && document.images[0].naturalWidth && document.images[0].alt))
        await page.screenshot({path:`target/${alias}-${width}.png`})
        await page.keyboard.press('Tab')
        await page.keyboard.press('Enter')
        assert.equal(await page.evaluate(() => document.activeElement.id),'product')
      }
    }
    await page.goto(site('cedar'))
    await page.getByText('Cedar Candle').waitFor()
    await page.goto(site('birch'))
    await page.getByText('Birch Candle').waitFor()
    await page.goBack()
    await page.getByText('Cedar Candle').waitFor()
    assert(!(await page.locator('body').innerText()).includes('Birch'))
    for (const query of ['store=cedar&sku=BIRCH','store=birch&sku=CANDLE','store=missing&sku=BIRCH']) {
      assert.equal(await page.evaluate(async url => (await fetch(url)).status,
        api + '/v1/storefront/product?' + query),404)
    }
    offline = true
    await page.reload()
    await page.getByText('Currently unavailable').waitFor()
    assert.equal(await page.locator('strong,span').count(),0)
    offline = 'stall'
    await page.reload()
    await page.getByText('Currently unavailable').waitFor()
    assert.equal(await page.locator('strong,span').count(),0)
    offline = false
    await page.getByRole('button').click()
    await page.getByText('In stock',{exact:true}).waitFor()
    files.set(site('cedar'),files.get(site('birch')))
    await page.reload()
    await page.getByText('Store unavailable',{exact:true}).waitFor()
    assert.deepEqual(errors,[])
    console.log('Both storefronts passed')
  }
} finally {
  routing?.close()
  await browser?.close()
  server.close()
  server.closeAllConnections()
}
