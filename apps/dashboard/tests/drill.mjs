import assert from 'node:assert/strict'
import {setTimeout as sleep} from 'node:timers/promises'
import {createHash,randomUUID} from 'node:crypto'
import {readFileSync,readdirSync} from 'node:fs'
import {join} from 'node:path'
import {once} from 'node:events'
import {log} from './routing.mjs'

async function until(check, limit=15000) {
  const start = performance.now()
  while (!check()) {
    assert(performance.now()-start < limit,'routing deadline exceeded')
    await sleep(40)
  }
}

function hash(dir) {
  const digest = createHash('sha256')
  for (const f of readdirSync(dir,{recursive:true}).sort()) {
    if (f.includes('.')) digest.update(f).update(readFileSync(join(dir,f)))
  }
  return digest.digest('hex')
}

async function database(command) {
  const ack = once(process.stdin,'data')
  process.stdin.resume()
  console.log(command)
  assert.equal((await ack)[0].toString(),'ack\n')
  process.stdin.pause()
}

export async function exercise({routing:r,browser,site,shop,fixtures}) {
  const hashes = () => fixtures.map(([alias]) => hash(join(shop,'dist',alias)))
  const before = hashes()
  await r.begin()
  const context = await browser.newContext({ignoreHTTPSErrors:true})
  const pages = await Promise.all(fixtures.map(async ([alias,,,name]) => {
    const page = await context.newPage()
    page.setDefaultTimeout(5000)
    await page.goto(site(alias))
    await page.getByText(name,{exact:true}).waitFor()
    await page.evaluate(() => { window.sessionMarker = crypto.randomUUID() })
    return page
  }))
  const [cedar,birch] = pages
  const sessions = () => Promise.all(pages.map(p => p.evaluate(() => window.sessionMarker)))
  const initial = await sessions()
  const click = (p,name) => p.getByRole('button',{name,exact:true}).click()
  await click(cedar,'Add to bag')
  assert.equal(await birch.getByText(/In your bag/).count(),0)
  const key = randomUUID()
  const payload = JSON.stringify({items:[{product_id:'40000000-0000-4000-8000-000000000001',quantity:1}]})
  // Only this authorized synthetic client holds the fixture credential.
  const pending = {key,payload}
  async function order(actor='a',business='10000000-0000-4000-8000-000000000001') {
    return r.submit(site('api'),{
      'Content-Type':'application/json','Idempotency-Key':pending.key,
      'Authorization':'Bearer fixture-' + actor,'X-Business-Id':business},pending.payload)
  }
  async function deny(name) {
    for (const args of [['b'],['a','10000000-0000-4000-8000-000000000002']]) {
      const count = r.attempts.length
      assert.equal((await order(...args)).status,403)
      assert.equal(r.attempts.length,count + 1)
      assert.equal(r.attempts.at(-1).name,name)
    }
    assert.equal((await r.forward('/v1/storefront/product?store=birch&sku=CANDLE')).status,404)
  }
  async function read(name) {
    for (const [index,page] of pages.entries()) {
      const response = page.waitForResponse(res => res.url().startsWith(site('api') + '/v1/storefront/product?'))
      await click(page,await page.getByText('Currently unavailable').count() ? 'Try again' : 'Check availability')
      const result = await response
      assert.equal(result.status(),name ? 200 : 503)
      if (name) {
        assert.equal(r.attempts.at(-1).name,name)
        assert.equal((await result.json()).name,fixtures[index][3])
        await page.getByText(fixtures[index][5],{exact:true}).waitFor()
      } else {
        await page.getByText('Currently unavailable').waitFor()
        assert.equal(await page.locator('strong,span').count(),0)
        assert.equal(await page.getByRole('button',{name:/pay|checkout|submit/i}).count(),0)
      }
    }
    await cedar.getByText('In your bag · CANDLE × 1').waitFor()
    assert.deepEqual(await sessions(),initial)
  }
  async function switchTo(name,start,limit) {
    await until(() => r.selected() === name,limit)
    await read(name)
    const elapsed = Math.ceil(performance.now()-start)
    log('verified reads',{name,elapsed})
    assert(elapsed <= limit)
  }

  await read('primary')
  await deny('primary')
  await assert.rejects(order(),{code:'ECONNRESET'})
  assert(r.dropped())
  const original = r.attempts.at(-1)
  assert.equal(original.name,'primary')
  const lost = performance.now()
  r.nodes.primary.child.kill('SIGKILL')
  await switchTo('backup',lost,6000)
  await deny('backup')

  for (const [field,value] of [['environment','staging'],['major',2],['database','stale'],['release','unknown']]) {
    const backup = r.nodes.backup
    const old = backup[field]
    backup[field] = value
    const count = r.attempts.length
    assert.equal((await order()).status,503)
    await read(null)
    assert.equal(r.attempts.length,count)
    backup[field] = old
  }
  r.pin('maintenance')
  await read(null)
  r.pin('backup')
  await read('backup')
  r.pin('auto')
  const writes = r.attempts.filter(a => a.write).length
  // A fresh primary also loses readiness against the blocked shared table.
  await r.replace('primary')
  await database('BLOCK_DB')
  await until(() => !r.selected() && r.nodes.primary.bad >= 2,6000)
  await read(null)
  assert(r.nodes.primary.bad >= 2 && r.nodes.backup.bad >= 2)
  r.pin('backup')
  await database('RESTORE_DB')
  await switchTo('backup',performance.now(),15000)
  assert.equal(r.attempts.filter(a => a.write).length,writes)
  assert.deepEqual(pending,{key,payload})
  const recovered = await order()
  assert.equal(recovered.status,201)
  assert.deepEqual(await recovered.json(),r.dropped())
  const replay = r.attempts.at(-1)
  assert.equal(replay.name,'backup')
  assert(original.id && replay.id && original.id !== replay.id)
  log('recovered',{first:original.id,second:replay.id})

  await r.replace('primary')
  r.pin('auto')
  await until(() => r.nodes.primary.good >= 2)
  assert.equal(r.selected(),'backup')
  await r.nodes.primary.disconnect()
  await until(() => r.nodes.primary.bad >= 1)
  assert.equal(r.nodes.primary.good,0)
  await read('backup')
  await r.replace('primary')
  await switchTo('primary',performance.now(),15000)
  assert(r.nodes.primary.good >= 5)
  const failure = performance.now()
  await r.nodes.primary.disconnect()
  await switchTo('backup',failure,6000)
  r.pin('primary')
  await read(null)
  r.pin('backup')
  await read('backup')
  r.pin('auto')
  await r.nodes.backup.disconnect()
  await until(() => !r.selected(),6000)
  await read(null)
  await r.replace('primary')
  await switchTo('primary',performance.now(),15000)
  assert.deepEqual(hashes(),before)
  log('drill passed',{before,after:hashes()})
}
