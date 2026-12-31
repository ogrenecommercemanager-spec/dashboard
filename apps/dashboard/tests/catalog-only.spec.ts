import { expect as baseExpect, test, type Page } from '@playwright/test';
import { execFileSync } from 'node:child_process';
import { existsSync, writeFileSync } from 'node:fs';

const expect = baseExpect.configure({timeout:30000});

test.use({trace:'off', video:'off', screenshot:'off'});
test('catalog-only access follows the active membership on web and iOS', async ({page,context,request,baseURL})=>{
  test.skip(process.env.STAFF_TEST !== '1','requires disposable owner API, auth emulator and simulator');
  test.setTimeout(300000);
  expect(baseURL).toBe('http://127.0.0.1:15131');
  const run = crypto.randomUUID().toUpperCase();
  const password = crypto.randomUUID();
  const email = run+'@example.invalid';
  const button = (p:Page,name:string)=>p.getByRole('button',{name,exact:true});
  async function register(p:Page,address:string) {
    await p.goto('/');
    await p.getByLabel('Email',{exact:true}).fill(address);
    await p.getByLabel('Password').fill(password);
    await button(p,'Create account').click();
    await expect(p.getByLabel('Business name')).toBeVisible();
  }
  async function invite(name:string,product:string,role:string) {
    const p = await context.newPage();
    await register(p,crypto.randomUUID()+'@example.invalid');
    await p.getByLabel('Business name').fill(name);
    const created = p.waitForResponse(r=>r.url().endsWith('/v1/businesses') && r.status()===201);
    await button(p,'Create business').click();
    const id = (await (await created).json()).id;
    await p.getByLabel('Product name').fill(product);
    await p.getByLabel('Slug',{exact:true}).fill('sample');
    await p.getByLabel('Price (USD)').fill('12.95');
    const saved = p.waitForResponse(r=>r.url().endsWith('/v1/products') && r.status()===201);
    await button(p,'Create product').click();
    const row = await (await saved).json();
    await expect(p.getByLabel('Order ID',{exact:true}).first()).toBeVisible();
    await p.getByLabel('Staff email').fill(email);
    await p.getByLabel('Staff role').selectOption(role);
    await button(p,'Create invitation').click();
    const code = await p.getByLabel('Share this code').inputValue();
    return {p,id,row,code};
  }
  const a = await invite('Cedar','Cedar Mug','catalog_only');
  const b = await invite('Birch','Birch Bowl','employee');
  await register(page,email);
  await button(page,'Verify test email').click();
  const join = async (code:string)=>{
    await page.getByLabel('Invitation code').fill(code);
    await button(page,'Join business').click();
  };
  await join(a.code);
  await expect(button(page,'Cedar Mug')).toBeVisible();
  await expect(page.getByText(email+' · Catalog only')).toBeVisible();
  const login = await request.post('http://127.0.0.1:19099/identitytoolkit.googleapis.com/v1/accounts:signInWithPassword?key=demo-only',
    {data:{email,password,returnSecureToken:true}});
  expect(login.status()).toBe(200);
  const auth = 'Bearer '+(await login.json()).idToken;
  async function denied(store:string,path:string,method='GET',data?:object) {
    const response = await request.fetch('/v1/'+path,{method,data,headers:{
      Authorization:auth,'X-Business-Id':store,'Idempotency-Key':crypto.randomUUID()}});
    console.log(method,path,response.status(),response.headers()['x-request-id']);
    expect(response.status(),path).toBe(403);
  }
  const item = 'products/'+a.row.id;
  await denied(b.id,'products');
  await denied(b.id,'products/'+b.row.id,'PATCH',{name:'Forbidden'});
  await denied(a.id,item,'PATCH',{unit_price_minor:1});
  await denied(a.id,item+'/inventory','PATCH',{version:crypto.randomUUID(),available:1,delta:1});
  await denied(a.id,'orders/'+crypto.randomUUID()+'/fulfillment','POST',{status:'shipped',tracking:'TEST',quantity:1});
  await denied(a.id,'orders','POST',{items:[{product_id:a.row.id,quantity:1}]});
  await denied(a.id,'memberships');
  await denied(a.id,'invitations','POST',{email:'blocked@example.invalid',role:'admin'});
  await denied(a.id,'stripe/status');
  await denied(a.id,'pricing');
  await denied(a.id,'agent-grants','POST',{product_id:a.row.id});
  await denied(a.id,'agent-mode','POST',{mode:'paused'});
  await denied(a.id,'ownership');
  const direct = await context.newPage();
  await direct.goto('/?review='+a.id);
  await direct.getByLabel('Email',{exact:true}).fill(email);
  await direct.getByLabel('Password').fill(password);
  await button(direct,'Sign in').click();
  await expect(direct.getByText(/don’t have access to this plan review/)).toBeVisible();
  await expect(direct.getByRole('region',{name:'Plan review'})).toHaveCount(0);
  await direct.close();
  const hidden = async ()=>{
    for (const name of ['Load order','Create draft order','Create invitation','Refresh terms']) {
      await expect(button(page,name)).toHaveCount(0);
    }
    await expect(page.getByRole('heading',{name:'Agent access'})).toHaveCount(0);
    await expect(page.getByLabel('Price (USD)')).toHaveCount(0);
  };
  await button(page,'Cedar Mug').click();
  await hidden();
  await page.getByLabel('Product name').fill('Cedar Web');
  await button(page,'Save changes').click();
  await expect(button(page,'Cedar Web')).toBeVisible();
  await join(b.code);
  await expect(button(page,'Birch Bowl')).toBeVisible();
  await expect(button(page,'Load order')).toBeVisible();
  await page.getByRole('combobox',{name:'Business',exact:true}).selectOption(a.id);
  await expect(button(page,'Cedar Web')).toBeVisible();
  await expect(button(page,'Birch Bowl')).toHaveCount(0);
  await hidden();

  const device = process.env.DEVICE!;
  const bundle = 'local.oem.catalog.staff';
  execFileSync('xcrun',['simctl','launch','--terminate-running-process',device,bundle],{env:{
    ...process.env,SIMCTL_CHILD_STAFF_EMAIL:email,SIMCTL_CHILD_STAFF_PASSWORD:password,
    SIMCTL_CHILD_STAFF_RUN:run,SIMCTL_CHILD_STAFF_A:a.id,SIMCTL_CHILD_STAFF_B:b.id}});
  const dir = execFileSync('xcrun',['simctl','get_app_container',device,bundle,'data']).toString().trim()+'/Documents/'+run+'/';
  const waitFor = (file:string)=>expect.poll(()=>existsSync(dir+'failed')?'failed':existsSync(dir+file)?file:'waiting',
    {timeout:60000}).toBe(file);
  await waitFor('edited');
  await button(page,'Refresh catalog').click();
  await expect(button(page,'Cedar Mobile')).toBeVisible();
  await hidden();
  const evidence = '../../docs/evidence/tb-08-4';
  await page.locator('section').filter({has:button(page,'Cedar Mobile')}).last().screenshot({path:evidence+'-web.png'});
  execFileSync('xcrun',['simctl','io',device,'screenshot',evidence+'-ios.png']);
  const loading = a.p.waitForResponse(r=>r.url().endsWith('/v1/memberships'));
  await button(a.p,'Refresh invitations').click();
  const roster = await (await loading).json();
  const member = roster.find((row:{email:string})=>row.email===email.toLowerCase());
  expect(member.role).toBe('catalog_only');
  await denied(a.id,'memberships/'+member.id,'PATCH',{role:'admin'});
  await button(a.p,'Remove access').click();
  await button(a.p,'Confirm removal').click();
  await expect(a.p.getByText('Access removed.')).toBeVisible();
  writeFileSync(dir+'revoked','');
  await denied(a.id,item,'PATCH',{name:'Revoked'});
  await button(page,'Refresh catalog').click();
  await expect(page.getByText(/Your access changed/)).toBeVisible();
  await expect(button(page,'Cedar Mobile')).toHaveCount(0);
  await expect(button(page,'Birch Bowl')).toBeVisible();
  await button(a.p,'Refresh catalog').click();
  await expect(button(a.p,'Cedar Mobile')).toBeVisible();
  await expect(a.p.getByText(/USD 12.95/).first()).toBeVisible();
  await waitFor('passed');
  await button(b.p,'Refresh invitations').click();
  await button(b.p,'Make Catalog only').click();
  await button(b.p,'Confirm change').click();
  await expect(b.p.getByText('Role changed to Catalog only.')).toBeVisible();
  await button(page,'Refresh access').click();
  await expect(page.getByText(email+' · Catalog only')).toBeVisible();
  await expect(button(page,'Birch Bowl')).toBeVisible();
  await hidden();
});
