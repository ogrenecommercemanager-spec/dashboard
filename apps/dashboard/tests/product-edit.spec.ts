import { expect, test, type Page } from '@playwright/test';
import { execFileSync } from 'node:child_process';
import { existsSync, writeFileSync } from 'node:fs';

test.use({trace:'off', video:'off', screenshot:'off'});
test('one dashboard price edit reaches the simulator and published SKU', async ({page, context, request, baseURL}) => {
  test.skip(process.env.EDIT_TEST !== '1','requires disposable oem082-live, starter and simulator');
  test.setTimeout(180000);
  expect(baseURL).toBe('http://127.0.0.1:15131');
  const device = process.env.DEVICE!;
  const run = crypto.randomUUID().toUpperCase();
  const email = run + '@example.invalid';
  const password = crypto.randomUUID();
  const login = await request.post('http://127.0.0.1:19099/identitytoolkit.googleapis.com/v1/accounts:signUp?key=demo-only',
    {data:{email,password,returnSecureToken:true}});
  expect(login.status()).toBe(200);
  const auth = {Authorization:'Bearer '+(await login.json()).idToken};
  const owner = (await (await request.get('/v1/me',{headers:auth})).json()).id;
  expect(owner).toMatch(/^[a-f0-9-]{36}$/);
  const cedar = '10000000-0000-4000-8000-000000000001';
  const birch = '10000000-0000-4000-8000-000000000002';
  const product = '40000000-0000-4000-8000-000000000001';
  const other = '40000000-0000-4000-8000-000000000002';
  const sql = (query:string) => execFileSync('docker',['exec','oem082-live','psql','-U','postgres',
    '-v','ON_ERROR_STOP=1','-Atc',query]).toString().trim();
  sql(`INSERT INTO businesses(id,name,created_by,creation_key)
         VALUES ('${cedar}','Cedar','${owner}',gen_random_uuid()) ON CONFLICT DO NOTHING;
       INSERT INTO memberships(id,business_id,user_id,role,status)
         SELECT gen_random_uuid(),'${cedar}','${owner}','owner','active'
         WHERE NOT EXISTS (SELECT FROM memberships WHERE user_id='${owner}' AND business_id='${cedar}');
       INSERT INTO businesses(id,name) VALUES ('${birch}','Birch') ON CONFLICT DO NOTHING;
       INSERT INTO products(business_id,id,name,slug,unit_price_minor,currency) VALUES
         ('${cedar}','${product}','Cedar Candle','cedar-candle',1295,'USD'),
         ('${birch}','${other}','Birch Candle','birch-candle',2399,'USD')
         ON CONFLICT(id) DO UPDATE SET unit_price_minor=excluded.unit_price_minor;
       INSERT INTO checkout_offers(business_id,product_id,stock,discount,shipping,tax)
         VALUES ('${cedar}','${product}',4,0,0,0),('${birch}','${other}',3,0,0,0) ON CONFLICT DO NOTHING;
       INSERT INTO product_variants(business_id,product_id,sku,published)
         VALUES ('${cedar}','${product}','CANDLE',true),('${birch}','${other}','BIRCH',true) ON CONFLICT DO NOTHING;`);
  const headers = {...auth,'X-Business-Id':cedar};
  const read = async () => (await (await request.get('/v1/products',{headers})).json())[0];
  const before = await read();
  expect(before).toMatchObject({id:product,unit_price_minor:1295,version:expect.any(String)});
  const patch = async (store:string,id:string,price:number,status:number) => {
    const result = await request.patch('/v1/products/'+id,{headers:{...auth,'X-Business-Id':store},
      data:{unit_price_minor:price,expected_version:before.version}});
    console.log(result.status(),result.headers()['x-request-id']);
    expect(result.status()).toBe(status);
  };
  await patch(cedar,product,-1,400);
  await patch(birch,other,100,403);
  await patch(cedar,other,100,404);

  // Serve the pinned starter locally and pass its public GETs to the real Vite proxy.
  async function shop(alias:string) {
    const tab = await context.newPage();
    const site = 'https://'+alias+'.localhost:8443';
    await tab.route(site+'/**', route=>{
      const path = new URL(route.request().url()).pathname;
      return route.fulfill({path:process.env.OEM_STARTER+'/shop/dist/'+alias+(path==='/'?'/index.html':path)});
    });
    await tab.route('https://api.localhost:8443/v1/storefront/product?*',async route=>{
      const url = new URL(route.request().url());
      const response = await request.get(url.pathname+url.search);
      expect(response.status()).toBe(200);
      await route.fulfill({response,headers:{'access-control-allow-origin':site,'content-type':'application/json'}});
    });
    await tab.goto(site);
    return tab;
  }
  const publicA = await shop('cedar');
  const publicB = await shop('birch');
  await expect(publicA.getByText('$12.95')).toBeVisible();
  await expect(publicB.getByText('$23.99')).toBeVisible();
  const bundle = 'local.oem.catalog.read';
  execFileSync('xcrun',['simctl','launch','--terminate-running-process',device,bundle],{env:{
    ...process.env,SIMCTL_CHILD_READ_EMAIL:email,SIMCTL_CHILD_READ_PASSWORD:password,
    SIMCTL_CHILD_READ_RUN:run,SIMCTL_CHILD_READ_A:cedar,SIMCTL_CHILD_READ_EDIT:'1',SIMCTL_CHILD_READ_PRODUCT:product}});
  const dir = execFileSync('xcrun',['simctl','get_app_container',device,bundle,'data']).toString().trim()+'/Documents/'+run+'/';
  const waitFor = (file:string) => expect.poll(()=>existsSync(dir+file),{timeout:60000,message:file}).toBe(true);
  async function edit(tab:Page,amount:string) {
    await tab.goto('/');
    await tab.getByLabel('Email').fill(email);
    await tab.getByLabel('Password').fill(password);
    await tab.getByRole('button',{name:'Sign in'}).click();
    await tab.getByRole('button',{name:'Cedar Candle',exact:true}).click();
    const price = tab.getByLabel('Price (USD)');
    await expect(price).toHaveValue('12.95');
    await price.selectText();
    await price.pressSequentially(amount);
    return tab.getByRole('button',{name:'Save changes',exact:true});
  }
  const save = await edit(page,'1450');
  const second = await context.newPage();
  const stale = await edit(second,'999');
  await waitFor('ready');
  const path = '**/v1/products/'+product;
  const writes:string[] = [];
  page.on('request',r=>{if(r.method()==='PATCH') writes.push(r.url())});
  await context.setOffline(true);
  await save.click();
  await expect(page.getByText(/Offline. Changes/)).toBeVisible();
  expect(writes).toHaveLength(0);
  await context.setOffline(false);
  const loseResponse = process.env.LOSE_RESPONSE === '1';
  let received!: (response: {status(): number; headers(): Record<string,string>}) => void;
  const intercepted = new Promise<Parameters<typeof received>[0]>(resolve => received = resolve);
  if (loseResponse) {
    await page.route(path, async route => {
      received(await route.fetch());
      await route.abort();
    }, {times:1});
  }
  const sent = page.waitForRequest(path);
  const capture = loseResponse ? intercepted : page.waitForResponse(path);
  await save.click();
  const saved = await capture;
  expect(saved.status()).toBe(200);
  expect((await sent).postDataJSON()).toEqual({unit_price_minor:1450,expected_version:before.version});
  console.log('saved',saved.headers()['x-request-id']);
  if (loseResponse) {
    await expect(page.getByText(/Save unconfirmed/)).toBeVisible();
    await expect(save).toBeDisabled();
    await page.getByRole('button',{name:'Reload catalog'}).click();
    await expect(page.getByText(/USD 14.50/).first()).toBeVisible();
  } else {
    await expect(page.getByText('Product updated.')).toBeVisible();
  }
  writeFileSync(dir+'refresh','');
  await publicA.reload();
  await publicB.reload();
  await expect(publicA.getByText('$14.50')).toBeVisible();
  await expect(publicB.getByText('$23.99')).toBeVisible();
  await waitFor('passed');
  const evidence = '../../docs/evidence/tb-08-2';
  await publicA.screenshot({path:evidence+'-store.png'});
  await page.getByRole('listitem').filter({hasText:'Cedar Candle'}).first().screenshot({path:evidence+'-web.png'});
  execFileSync('xcrun',['simctl','io',device,'screenshot',evidence+'-ios.png']);
  const conflict = second.waitForResponse(path);
  await stale.click();
  const denied = await conflict;
  expect(denied.status()).toBe(409);
  console.log('conflict',denied.headers()['x-request-id']);
  await expect(second.getByText(/Another editor changed/)).toBeVisible();
  await second.getByRole('button',{name:'Reload catalog'}).click();
  await expect(second.getByText(/USD 14.50/).first()).toBeVisible();
  expect(writes).toHaveLength(1);
  expect((await read()).unit_price_minor).toBe(1450);
  expect(saved.headers()['x-request-id']).toMatch(/^[a-f0-9-]{36}$/);
  expect(sql("SELECT count(*) FROM audit_events WHERE request_id='"+saved.headers()['x-request-id']+"' AND action='product.updated'")).toBe('1');
});
