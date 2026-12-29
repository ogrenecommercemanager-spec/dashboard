// Served only by the isolated Rust test. Load the generated client without a dashboard session.
const {chromium} = require('playwright')
const {buildSync, transformSync} = require('esbuild')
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
    // Bundle the real dashboard catalog against the same disposable Axum origin.
    const dashboard = buildSync({
      stdin: {contents: `import {createRoot} from 'react-dom/client';
        import {Catalog} from './Catalog';
        createRoot(document.getElementById('root')).render(<Catalog/>);`,
        loader:'tsx',resolveDir:require('node:path').resolve(__dirname,'../src')},
      jsx:'automatic',bundle:true,write:false
    }).outputFiles[0].text
    async function editor() {
      const owner = await browser.newPage()
      owner.setDefaultTimeout(5000)
      await owner.route('**/dashboard', route => route.fulfill({
        contentType:'text/html',body:'<div id="root" class="owner"></div>'
      }))
      await owner.goto(process.argv[2]+'/dashboard')
      await owner.addStyleTag({path:require.resolve('../src/owner.css')})
      await owner.addScriptTag({content:dashboard})
      const click = name => owner.getByRole('button',{name,exact:true}).click()
      await click('Store A')
      await click('Cedar Candle')
      assert.equal(await owner.getByRole('region',{name:'Storefront'}).count(),0)
      await click('Load inventory')
      await owner.getByText('Available to sell: 1',{exact:true}).waitFor()
      return owner
    }
    async function save(owner, quantity) {
      await owner.getByLabel('New available quantity').fill(String(quantity))
      await owner.getByRole('button',{name:'Save inventory'}).click()
    }
    const first = await editor()
    const second = await editor()
    await save(first,0)
    await first.getByText('Available to sell: 0',{exact:true}).waitFor()
    await save(second,3)
    await second.getByText('Stock changed. Reload and review before saving.').waitFor()
    await page.goto(process.argv[2]+'/?cedar#cedar')
    await page.getByText('Out of stock',{exact:true}).waitFor({timeout:5000})
    await first.getByRole('group',{name:'Inventory',exact:true}).screenshot({path:'target/inventory.png'})
    await page.screenshot({path:'target/sold-out.png'})
    await save(first,1)
    await first.getByText('Available to sell: 1',{exact:true}).waitFor()
    await page.reload()
    await page.getByText('In stock',{exact:true}).waitFor({timeout:5000})
    await save(first,2)
    await first.getByText('Available to sell: 2',{exact:true}).waitFor()
    page.setDefaultTimeout(5000)
    const click = name => page.getByRole('button',{name,exact:true}).click()
    await click('Add to cart')
    await page.getByText('$21.50',{exact:true}).waitFor()
    await page.getByLabel('Quantity').fill('2')
    assert.equal(await page.getByRole('button',{name:'Confirm order draft'}).count(),0)
    await click('Update cart')
    await page.getByText('$39.50',{exact:true}).waitFor()
    const setPrice = async cents => {
      const response = await first.request.patch(process.argv[2]+'/v1/products/40000000-0000-4000-8000-000000000001',{
        headers:{Authorization:'Bearer fixture-a','X-Business-Id':'10000000-0000-4000-8000-000000000001'},
        data:{unit_price_minor:cents}
      })
      assert.equal(response.status(),200)
    }
    await setPrice(1801)
    const blocked = page.waitForResponse(r=>r.url().endsWith('/cart/drafts'))
    await click('Confirm order draft')
    assert.equal((await blocked).status(),409)
    await page.getByText('$39.52',{exact:true}).waitFor()
    await page.getByText('Your total changed from $39.50 to $39.52.',{exact:false}).waitFor()
    await page.screenshot({path:'target/cart-review.png',fullPage:true})
    // Lose the first successful response after the transaction commits.
    let created, key
    await page.route('**/cart/drafts',async route=>{
      key=route.request().headers()['idempotency-key']
      const response=await route.fetch()
      created=await response.json()
      await route.abort()
    },{times:1})
    await click('Accept updated prices')
    await page.getByText(/Could not confirm the result/).waitFor()
    await page.reload()
    const retried=page.waitForResponse(r=>r.url().endsWith('/cart/drafts'))
    await click('Retry confirmation')
    const replay=await retried
    assert.equal(replay.request().headers()['idempotency-key'],key)
    assert.deepEqual(await replay.json(),created)
    await page.getByText('Draft saved for $39.52. No payment taken.',{exact:true}).waitFor()
    await setPrice(1800)
    await save(first,1)
    await first.getByText('Available to sell: 1',{exact:true}).waitFor()
  } finally { await browser.close() }
}
run().catch(error => { console.error(error); process.exitCode=1 })
