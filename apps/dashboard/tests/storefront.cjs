// Served only by the isolated Rust test. Load the generated client without a dashboard session.
const {chromium} = require('playwright')
const {transformSync} = require('esbuild')
const fs = require('node:fs')
const assert = require('node:assert/strict')
async function run() {
  const browser = await chromium.launch()
  try {
    const page = await browser.newPage({viewport:{width:760,height:390}})
    const client = fs.readFileSync(require.resolve('../src/catalog.generated.ts'),'utf8')
    await page.route('**/client.js', route => route.fulfill({
      contentType:'text/javascript', body:transformSync(client,{loader:'ts',format:'esm'}).code
    }))
    for (const [store,name,price,badge] of [['cedar','Cedar Candle','$18.00','In stock'],['birch','Birch Candle','$22.00','Out of stock']]) {
      await page.goto(process.argv[2] + '/?' + store + '#' + store)
      await page.getByText(badge,{exact:true}).waitFor({timeout:5000})
      assert.equal(await page.locator('h1').innerText(),name)
      assert.equal(await page.locator('strong').innerText(),price)
      await page.screenshot({path:'target/'+store+'.png'})
    }
  } finally { await browser.close() }
}
run().catch(error => { console.error(error); process.exitCode=1 })
