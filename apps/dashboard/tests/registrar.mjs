// Test-only registrar, DNS zone, clock and operator inbox. Accessible solely
// through the capability-protected provider listener, never the shop bundle.
import assert from 'node:assert/strict'
export function registrar() {
  const observations = new Map(), snapshots = new Map(), dns = new Map()
  const transfers = new Map()
  const clock = {day:1}
  function facts(host) {
    if (!observations.has(host)) observations.set(host,{
      price:2000,renewal:2000,usd:true,annual:true,available:true,bounded:true,
      premium:false,permission:'',outcome:'confirmed',expiry:366,debit:336,cutoff:326,
      auto:true,synced:true,tls:91,https:true,transfer:'',payment_declined:false
    })
    return observations.get(host)
  }
  function zone(host) {
    if (!dns.has(host)) dns.set(host,{mx:'mail.example.test',txt:'',points_here:false})
    return dns.get(host)
  }
  function observe(path,data) {
    if (path==='/publish') {
      // Storefront writes are serialized. A late callback must never restore
      // a disconnected route or replace a more recent transfer receipt.
      const revision=s=>Object.values(s.domains).reduce((n,d)=>n+d.ledger.length,0)
      const prior=snapshots.get(data.business)
      if (prior && revision(prior)>revision(data)) return {}
      snapshots.set(data.business,data)
      // Model a registrar-hosted transfer handoff. Only a receipt is stored.
      for (const [host,d] of Object.entries(data.domains)) {
        if (d.transfer==='pending') transfers.set(d.transfer_request,{host,registrar:d.registrar,business:data.business})
      }
      return {}
    }
    assert.equal(path,'/facts')
    const f=facts(data.host), z=zone(data.host)
    if (data.managed && data.action==='verify' && data.challenge) {
      z.txt=data.challenge
      z.points_here=true
    }
    const held = [...snapshots.values()].some(s=>s.business!==data.business &&
      (s.domains[data.host]?.managed || s.domains[data.host]?.verified))
    return {...f,...z,available:f.available && !held,day:clock.day,transfer:transfers.has(data.transfer_request)?f.transfer:''}
  }
  function route({origin,url,files,site,bindings,res}) {
    const host=url.hostname
    const owner=[...snapshots.values()].find(s=>s.routes.includes(host))
    const valid = h => {
      const d=owner?.domains[h], z=zone(h), f=facts(h)
      return d?.routed && d.verified && d.challenge===z.txt && z.points_here && f.https &&
        Math.min(d.tls,f.tls)>clock.day && (!d.expiry || d.expiry>clock.day)
    }
    if (!owner || !valid(host) || !owner.primary || !valid(owner.primary)) {
      files.delete(origin)
      bindings.delete(origin)
      res.writeHead(503,{'Cache-Control':'no-store'}).end()
      return false
    }
    if (host!==owner.primary) {
      const target='https://'+owner.primary+':'+url.port
      res.writeHead(308,{Location:target+url.pathname+url.search,'Cache-Control':'no-store'}).end()
      return false
    }
    const alias=owner.business.endsWith('1')?'cedar':'birch'
    const assets=new Map(files.get(site(alias)))
    const meta=`<meta name="oem-domain" content="${origin}" data-store="${alias}"><link rel="canonical" href="${origin}/">`
    assets.set('index.html',Buffer.from(assets.get('index.html').toString().replace('</head>',meta+'</head>')))
    files.set(origin,assets)
    bindings.set(origin,site('api'))
    return true
  }
  function queue() {
    const rows=[]
    for (const snapshot of snapshots.values()) {
      for (const [host,d] of Object.entries(snapshot.domains)) {
        if ((!d.expiry && !d.managed && !d.verified) || d.transfer==='complete' || host.split('.').length>2) continue
        const due=Math.min(...[d.debit,d.cutoff,d.expiry].filter(Number.isInteger))
        rows.push({host,business:snapshot.business,manager:d.managed?'OEM':'Business',due,expiry:d.expiry,
          renewal:d.renewal,synced:d.synced,cutoff:d.cutoff,debit:d.debit,tls:d.tls,auto:d.auto,transfer:d.transfer,alerts:d.alerts.filter(a=>!a.resolved)})
      }
    }
    return rows.sort((a,b)=>a.due-b.due)
  }
  return {clock,observe,route,queue,facts,zone,snapshots,transfers}
}
