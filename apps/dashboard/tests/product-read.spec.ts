import { expect, test } from '@playwright/test';
import { execFileSync } from 'node:child_process';
import { existsSync, writeFileSync } from 'node:fs';

test.use({trace:'off', video:'off', screenshot:'off'});
test('one authorized catalog row across web and SwiftUI', async ({page, request, baseURL}) => {
  test.skip(process.env.READ_TEST !== '1', 'requires disposable oem081-live and simulator');
  test.setTimeout(180000);
  expect(baseURL).toBe('http://127.0.0.1:15131');
  const device = process.env.DEVICE!;
  const run = crypto.randomUUID().toUpperCase();
  const password = crypto.randomUUID();
  const evidence = '../../docs/evidence/tb-08-1';
  async function seed(name: string, product: string, cents: number) {
    const email = crypto.randomUUID() + '@example.invalid';
    const login = await request.post('http://127.0.0.1:19099/identitytoolkit.googleapis.com/v1/accounts:signUp?key=demo-only',
      {data:{email,password,returnSecureToken:true}});
    expect(login.status()).toBe(200);
    const headers = {Authorization:'Bearer ' + (await login.json()).idToken};
    const me = await request.get('/v1/me',{headers});
    expect(me.status()).toBe(200);
    const user = (await me.json()).id;
    const business = await request.post('/v1/businesses',{headers:{...headers,'Idempotency-Key':crypto.randomUUID()},data:{name}});
    expect(business.status()).toBe(201);
    const id = (await business.json()).id;
    const data = {name:product,slug:'sample',unit_price_minor:cents};
    const created = await request.post('/v1/products',{headers:{...headers,'X-Business-Id':id}, data});
    expect(created.status()).toBe(201);
    return {id,user,email,headers,row:{...data,id:(await created.json()).id,currency:'USD'}};
  }
  const a = await seed('A Cedar','Cedar Mug',1295);
  const b = await seed('B Birch','Birch Bowl',2399);
  async function read(headers:Record<string,string>, id:string, status:number, row?:object) {
    const response = await request.get('/v1/products',{headers:{...headers,'X-Business-Id':id}});
    expect(response.status()).toBe(status);
    console.log(status,response.headers()['x-request-id']);
    if (row) expect(await response.json()).toEqual([{...row,version:expect.any(String)}]);
  }
  await read(a.headers,a.id,200,a.row);
  await read(b.headers,b.id,200,b.row);
  await read(a.headers,b.id,403);
  await read(b.headers,a.id,403);
  for (const id of [a.user,b.id]) expect(id).toMatch(/^[a-f0-9-]{36}$/);
  const sql = (statement:string) => execFileSync('docker',['exec','oem081-live','psql','-U','postgres','-v','ON_ERROR_STOP=1','-c',statement]);
  sql("INSERT INTO memberships(id,user_id,business_id,role,status) VALUES(gen_random_uuid(),'"+a.user+"','"+b.id+"','employee','active')");
  const bundle = 'local.oem.catalog.read';
  execFileSync('xcrun',['simctl','launch','--terminate-running-process',device,bundle],{env:{
    ...process.env,SIMCTL_CHILD_READ_EMAIL:a.email,SIMCTL_CHILD_READ_PASSWORD:password,
    SIMCTL_CHILD_READ_RUN:run,SIMCTL_CHILD_READ_A:a.id,SIMCTL_CHILD_READ_B:b.id,SIMCTL_CHILD_READ_PRODUCT:a.row.id}});
  const dir = execFileSync('xcrun',['simctl','get_app_container',device,bundle,'data']).toString().trim()+'/Documents/'+run+'/';
  const waitFor = (file:string) => expect.poll(()=>existsSync(dir+file),{timeout:60000,message:file}).toBe(true);
  page.setDefaultTimeout(30000);
  await page.goto('/');
  await page.getByLabel('Email').fill(a.email);
  await page.getByLabel('Password').fill(password);
  await page.getByRole('button',{name:'Sign in'}).click();
  const choose = page.getByRole('combobox',{name:'Business',exact:true});
  await choose.selectOption(a.id);
  const catalog = page.locator('section').filter({has:page.getByRole('heading',{name:'Products',exact:true})}).last();
  const mug = catalog.getByRole('listitem').filter({hasText:'Cedar Mug'});
  await expect(mug).toContainText('USD 12.95');
  await waitFor('ready');
  await catalog.locator('ul').first().screenshot({path:evidence+'-web.png'});
  execFileSync('xcrun',['simctl','io',device,'screenshot',evidence+'-ios.png']);
  const refresh = page.getByRole('button',{name:'Refresh catalog'});
  const pattern = '**/v1/products?*';
  await page.route(pattern,route=>route.abort(),{times:1});
  await refresh.click();
  await expect(catalog).toContainText('Could not load products');
  await expect(mug).toHaveCount(0);
  await page.route(pattern,route=>route.fulfill({json:[]}),{times:1});
  await page.getByRole('button',{name:'Retry catalog'}).click();
  await expect(catalog).toContainText('No products yet');
  await refresh.click();
  await expect(mug).toBeVisible();
  let release!:()=>void;
  const hold = new Promise<void>(resolve=>release=resolve);
  await page.route(pattern,async route=>{const response=await route.fetch(); await hold; await route.fulfill({response});},{times:1});
  await refresh.click();
  await expect(catalog).toContainText('Working');
  await choose.selectOption(b.id);
  await expect(catalog).toContainText('Birch Bowl');
  const late = page.waitForResponse(r=>r.url().includes('/v1/products?'));
  release();
  await late;
  await expect(mug).toHaveCount(0);
  writeFileSync(dir+'switch','');
  await waitFor('switched');
  sql("UPDATE memberships SET status='revoked' WHERE business_id='"+b.id+"' AND user_id='"+a.user+"'");
  writeFileSync(dir+'revoked','');
  await read(a.headers,b.id,403);
  await refresh.click();
  await expect(page.getByText(/Your access changed/)).toBeVisible();
  await expect(mug).toBeVisible();
  await expect(catalog).not.toContainText('Birch Bowl');
  await waitFor('passed');
});
