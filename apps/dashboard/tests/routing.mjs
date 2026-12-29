// Local acceptance harness only. Destinations are spawned from the same test
// executable with one restricted database identity, never supplied by a browser.
import {spawn} from 'node:child_process'
import {createInterface} from 'node:readline'
import {request} from 'node:https'
import {createHash,randomUUID} from 'node:crypto'
import {readFileSync} from 'node:fs'
import assert from 'node:assert/strict'

const {DRILL_BIN, DRILL_DB, DRILL_PORT} = process.env
const release = createHash('sha256').update(readFileSync(DRILL_BIN)).digest('hex').slice(0,16)
const required = {environment:'local', major:1, database:DRILL_DB, release}
const compatible = node => Object.entries(required).every(([key,value]) => node[key] === value)
export const log = (event, fields={}) =>
  console.log(JSON.stringify({time:new Date().toISOString(),release,event,...fields}))

async function start(name) {
  const child = spawn(DRILL_BIN,['--ignored','--exact','storefront::failover::destination','--nocapture'],
    {env:{DRILL_DB,DRILL_PORT},stdio:['pipe','pipe','inherit']})
  const lines = createInterface({input:child.stdout})[Symbol.asyncIterator]()
  const next = async () => {
    const result = await lines.next()
    assert(!result.done,'API child exited during setup')
    return result.value
  }
  let match
  while (!match) match = (await next()).match(/LISTEN (\d+)/)
  const origin = 'http://127.0.0.1:' + match[1]
  log('spawn',{name,pid:child.pid})
  return {...required,name,child,origin,up:false,good:0,bad:0,
    async disconnect() {
      child.stdin.write('disconnect\n')
      assert.equal(await next(),'DISCONNECTED')
      assert.equal((await fetch(origin + '/healthz')).status,200)
      assert.equal((await fetch(origin + '/readyz')).status,503)
    }}
}

async function healthy(node, canary) {
  if (!compatible(node)) return false
  const signal = AbortSignal.timeout(1000)
  const read = path => fetch(node.origin + path,{signal,redirect:'error'})
  try {
    if (!(await read('/readyz')).ok) return false
    if (canary) {
      for (const [alias,sku,name] of [['cedar','CANDLE','Cedar Candle'],['birch','BIRCH','Birch Candle']]) {
        const r = await read('/v1/storefront/product?store=' + alias + '&sku=' + sku)
        if (!r.ok || (await r.json()).name !== name) return false
      }
    }
    return true
  } catch { return false }
}

export function router() {
  const nodes = {}
  const attempts = []
  let mode = 'auto', timer, busy = false
  const eligible = node => node?.up && compatible(node)
  function select() {
    if (mode === 'maintenance') return null
    if (mode !== 'auto') return eligible(nodes[mode]) ? nodes[mode] : null
    return [nodes.primary,nodes.backup].find(eligible)
  }
  async function probe(initial=false) {
    if (busy) return
    busy = true
    try {
      await Promise.all(Object.values(nodes).map(async node => {
        const ok = await healthy(node,initial || (!node.up && node.good >= 4))
        node.good = ok ? node.good + 1 : 0
        node.bad = ok ? 0 : node.bad + 1
        const before = node.up
        if (node.bad >= 2 || !compatible(node)) node.up = false
        if (ok && (initial || node.good >= 5)) node.up = true
        if (before !== node.up || !ok || !node.up)
          log('probe',{name:node.name,ok,good:node.good,bad:node.bad,eligible:node.up})
      }))
    } finally { busy = false }
  }
  async function replace(name) {
    nodes[name]?.child.kill()
    nodes[name] = await start(name)
  }
  async function forward(path, init={}) {
    const node = select()
    if (!node) return new Response(null,{status:503})
    const write = init.method === 'POST'
    const entry = {name:node.name,write}
    attempts.push(entry)
    try {
      const r = await fetch(node.origin + path,{...init,signal:AbortSignal.timeout(3500),redirect:'error'})
      const data = await r.arrayBuffer()
      entry.id = r.headers.get('x-request-id')
      log('request',{...entry,status:r.status})
      return new Response(data,{status:r.status,headers:r.headers})
    } catch {
      log('connection failure',entry)
      return new Response(null,{status:503})
    }
  }
  // Private drill capability. No write endpoint is enabled for browser builds.
  const capability = randomUUID()
  let dropped
  async function receive(req,res) {
    if (req.headers['x-drill'] !== capability || req.headers.origin) return res.writeHead(404).end()
    try {
      const chunks = []
      for await (const part of req) chunks.push(part)
      const headers = {}
      for (const h of ['authorization','x-business-id','idempotency-key','content-type'])
        headers[h] = req.headers[h]
      const response = await forward('/v1/orders',{method:'POST',headers,body:Buffer.concat(chunks)})
      const body = Buffer.from(await response.arrayBuffer())
      if (response.status === 201 && !dropped) {
        dropped = JSON.parse(body)
        log('drop after commit',{id:response.headers.get('x-request-id')})
        res.destroy()
        return
      }
      res.writeHead(response.status).end(body)
    } catch { res.destroy() }
  }
  function submit(api,headers,body) {
    const url = new URL('/v1/orders',api)
    assert.equal(url.hostname,'api.localhost')
    return new Promise((resolve,reject) => {
      const req = request(url,{method:'POST',agent:false,rejectUnauthorized:false,
        lookup:(_host,_opts,done) => done(null,'127.0.0.1',4),family:4,
        signal:AbortSignal.timeout(4000),headers:{...headers,'x-drill':capability}},res => {
        const chunks = []
        res.on('data',chunk => chunks.push(chunk))
        res.on('error',reject)
        res.on('end',() => resolve(new Response(Buffer.concat(chunks),{status:res.statusCode})))
      })
      req.on('error',reject)
      req.end(body)
    })
  }
  return {nodes,attempts,forward,replace,receive,submit,dropped:() => dropped,
    selected:() => select()?.name,
    pin(value) { mode = value; log('override',{mode}) },
    async begin() {
      await replace('primary')
      await replace('backup')
      await probe(true)
      assert(nodes.primary.up && nodes.backup.up)
      timer = setInterval(() => probe(),2000)
    },
    close() {
      clearInterval(timer)
      for (const node of Object.values(nodes)) node.child.kill()
    },
  }
}
