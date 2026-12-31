// Disposable SQLx fixture only. No production authentication or external services.
const {chromium}=require('playwright')
const {buildSync}=require('esbuild')
const {execFileSync}=require('node:child_process')
const path=require('node:path')
const assert=require('node:assert/strict')
const [base,...orders]=process.argv.slice(2)
const business='10000000-0000-4000-8000-000000000001'
async function run(){
  assert.equal(new URL(base).hostname,'127.0.0.1')
  execFileSync('python3',['-c',
    'import sys,check_live;check_live.check_fulfillment(int(sys.argv[1]),sys.argv[2:])',
    new URL(base).port,...orders],{cwd:'../packages/contracts',stdio:'inherit'})
  const browser=await chromium.launch()
  try {
    const page=await browser.newPage({viewport:{width:800,height:760}})
    page.setDefaultTimeout(5000)
    const script=buildSync({
      stdin:{contents:`import {createRoot} from 'react-dom/client';
        import {FulfillmentPanel} from './FulfillmentPanel';
        createRoot(document.getElementById('root')).render(
          <FulfillmentPanel token="fixture-a" business="${business}"/>);`,
        loader:'tsx',resolveDir:path.resolve(__dirname,'../src')},
      jsx:'automatic',bundle:true,write:false
    }).outputFiles[0].text
    await page.route('**/dashboard',route=>route.fulfill({
      contentType:'text/html',body:'<meta charset="utf-8"><main class="owner" id="root"></main>'
    }))
    await page.goto(base+'/dashboard')
    await page.addStyleTag({path:require.resolve('../src/owner.css')})
    await page.addScriptTag({content:script})
    page.on('dialog',d=>d.accept())
    const click=name=>page.getByRole('button',{name,exact:true}).click()
    const wait=text=>page.getByText(text,{exact:true}).waitFor()
    async function load(id){
      await page.getByLabel('Order ID').fill(id)
      await click('Load order')
    }
    await load(orders[0])
    await wait('On hold · Check payment and returns')
    assert.equal(await page.getByRole('button',{name:'Mark shipped'}).count(),0)
    await load(orders[6])
    await wait('Paid · Awaiting fulfillment')
    assert.ok(await page.getByRole('button',{name:'Mark shipped'}).isDisabled())
    await page.getByLabel('Tracking number').fill('DEMO-1042')
    await click('Mark shipped')
    await wait('Shipped')
    await wait('DEMO-1042')
    await page.screenshot({path:'target/fulfillment-shipped.png'})
    await load(orders[7])
    await click('Mark ready for pickup')
    await wait('Ready for pickup')
    await page.screenshot({path:'target/fulfillment-ready.png'})
    if(process.env.OEM_IOS_DEVICE){
      execFileSync('xcrun',['simctl','spawn',process.env.OEM_IOS_DEVICE,
        path.resolve('target/fulfillment-parity'),base,orders[6],orders[7]],{stdio:'inherit',timeout:45000})
      await click('Load order')
    }else{
      await click('Confirm pickup')
    }
    await wait('Picked up')
    await page.screenshot({path:'target/fulfillment-collected.png'})
    if (process.env.OEM_IOS_DEVICE) {
      const order = orders[9]
      const url = base+'/v1/orders/'+order+'/fulfillment'
      const mobile = action => execFileSync('xcrun',['simctl','spawn',process.env.OEM_IOS_DEVICE,
        path.resolve('target/fulfillment-parity'),base,order,action,
        process.env.OEM_LOSE_SHIPMENT ? 'lost' : 'normal'],{stdio:'inherit',timeout:45000})
      const post = async (tracking, token, scope, expected) => {
        const response = await page.request.post(url,{
          headers:{Authorization:'Bearer '+token,'X-Business-Id':scope},
          data:{status:'shipped',quantity:2,tracking}
        })
        assert.equal(response.status(),expected)
        console.log('Shipment check',expected,response.headers()['x-request-id'])
        if (expected===200) assert.equal((await response.json()).tracking,'MOBILE-083')
      }
      await post('DENIED','fixture-b',business,403)
      await post('DENIED','fixture-b','10000000-0000-4000-8000-000000000002',404)
      await load(order)
      await wait('Paid · Awaiting fulfillment')
      await page.screenshot({path:'target/mobile-before.png'})
      mobile('ship')
      await click('Load order')
      await wait('Shipped')
      await wait('MOBILE-083')
      assert.equal(await page.getByRole('button',{name:'Mark shipped'}).count(),0)
      await page.screenshot({path:'target/mobile-after.png'})
      mobile('relaunch')
      await post('MOBILE-083','fixture-a',business,200)
      await post('DIFFERENT','fixture-a',business,409)
      console.log('Dashboard refreshed the iOS shipment and verified replay behavior')
    }
    console.log('Browser verified blocked shipment, tracking, pickup readiness and collection')
  } finally {await browser.close()}
}
run().catch(error=>{console.error(error);process.exitCode=1})
