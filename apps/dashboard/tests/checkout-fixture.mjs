// Loopback test adapter only. No payment sessions, buyer credentials or orders.
export async function checkout({req,res,origin,url,bindings,upstream,fault}) {
  if (req.method === 'GET' && url.pathname === '/fixture/checkout/cedar') {
    res.writeHead(200,{'Content-Type':'text/plain','Cache-Control':'no-store'})
    return res.end('Test checkout · Cedar · No payment taken')
  }
  const source = req.headers.origin
  if (bindings.get(source) !== origin || req.method !== 'POST' ||
      url.pathname !== '/fixture/review') return res.writeHead(404).end()
  res.setHeader('Access-Control-Allow-Origin',source)
  res.setHeader('Cache-Control','no-store')
  if (fault === 'offline') return res.writeHead(503).end()
  try {
    let body = ''
    for await (const part of req) {
      body += part
      if (body.length > 512) return res.writeHead(400).end()
    }
    const item = JSON.parse(body)
    if (item.store !== 'cedar' || !new URL(source).hostname.startsWith('cedar')) return res.writeHead(403).end()
    const review = await fetch(upstream + '/v1/cart',{method:'POST',redirect:'error',
      headers:{'content-type':'application/json'},body,signal:AbortSignal.timeout(3000)})
    if (!review.ok) return res.writeHead(review.status).end()
    const quote = await review.json()
    if (fault === 'stale') quote.unit_price_minor += 1
    const destination = fault === 'foreign' ? 'https://foreign.invalid/' : origin + '/fixture/checkout/cedar'
    res.writeHead(200,{'Content-Type':'application/json','X-Request-Id':review.headers.get('x-request-id')})
    res.end(JSON.stringify({quote,destination}))
  } catch { res.writeHead(503).end() }
}
