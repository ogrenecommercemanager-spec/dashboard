import {expect as baseExpect, test} from '@playwright/test';
import {execFileSync} from 'node:child_process';
import {existsSync,writeFileSync} from 'node:fs';
import type {AgentReview} from '../src/catalog.generated';

const expect = baseExpect.configure({timeout:30000});
test.use({trace:'off',video:'off',screenshot:'off'});
test('owners review immutable description previews across web and iOS',async ({page,request,baseURL})=>{
  test.skip(process.env.REVIEW_TEST!=='1','requires local owner auth, simulator and disposable API');
  test.setTimeout(240000);
  expect(baseURL).toBe('http://127.0.0.1:15131');
  const run = crypto.randomUUID().toUpperCase();
  const email = run+'@example.invalid';
  const password = crypto.randomUUID();
  const button = (name:string)=>page.getByRole('button',{name,exact:true});
  await page.goto('/');
  await page.getByLabel('Email',{exact:true}).fill(email);
  await page.getByLabel('Password').fill(password);
  await button('Create account').click();
  await page.getByLabel('Business name').fill('Cedar Studio');
  const created = page.waitForResponse(r=>r.url().endsWith('/v1/businesses') && r.status()===201);
  await button('Create business').click();
  const store = (await (await created).json()).id;
  await page.getByLabel('Product name').fill('Cedar Candle');
  await page.getByLabel('Slug',{exact:true}).fill('cedar');
  const saved = page.waitForResponse(r=>r.url().endsWith('/v1/products') && r.status()===201);
  await button('Create product').click();
  const product = (await (await saved).json()).id;
  const login = await request.post('http://127.0.0.1:19099/identitytoolkit.googleapis.com/v1/accounts:signInWithPassword?key=demo-only',
    {data:{email,password,returnSecureToken:true}});
  expect(login.status()).toBe(200);
  const headers = {Authorization:'Bearer '+(await login.json()).idToken,'X-Business-Id':store};
  const path = '/v1/agent-reviews';
  const card = page.getByRole('article',{name:'Description review'});
  async function latest():Promise<AgentReview> {
    const result = await request.get(path,{headers});
    expect(result.status()).toBe(200);
    return (await result.json())[0];
  }
  async function submit(row:AgentReview,status:number,extra:object={},scope=headers) {
    const {product_id,product_version,revision,policy} = row;
    const response = await request.post(path,{headers:scope,
      data:{product_id,product_version,revision,policy,decision:'approved',...extra}});
    console.log('Review',response.status(),response.headers()['x-request-id']);
    expect(response.status()).toBe(status);
    return response.json();
  }
  await button('Allow description drafts').click();
  await button('Run test agent').click();
  await expect(card).toContainText('Awaiting approval');
  const rejected = await latest();
  await button('Reject draft').click();
  await expect(card).toContainText('Rejected');
  await submit(rejected,409);
  await button('Run test agent').click();
  await expect(card).toContainText('Awaiting approval');
  const stale = await latest();
  await button('Run test agent').click();
  await expect(card).not.toContainText(stale.revision);
  await submit(stale,409);
  const web = await latest();
  await submit(web,400,{deploy:true});
  await submit(web,409,{policy:'shared-code'});
  await submit(web,409,{product_version:crypto.randomUUID()});
  await submit(web,403,{}, {...headers,'X-Business-Id':crypto.randomUUID()});
  const evidence = '../../docs/evidence/tb-08-5';
  await card.screenshot({path:evidence+'-web.png'});
  await button('Approve simulation').click();
  await expect(card).toContainText('Approved · Simulation complete');
  const receipt = await latest();
  expect(receipt.status).toBe('simulated');
  expect(await submit(web,200)).toEqual(receipt);
  console.log('Web receipt',receipt.request_id);
  const device = process.env.DEVICE!;
  const bundle = 'local.oem.catalog.review';
  execFileSync('xcrun',['simctl','launch','--terminate-running-process',device,bundle],{env:{
    ...process.env,SIMCTL_CHILD_REVIEW_EMAIL:email,SIMCTL_CHILD_REVIEW_PASSWORD:password,
    SIMCTL_CHILD_REVIEW_RUN:run,SIMCTL_CHILD_REVIEW_STORE:store,SIMCTL_CHILD_REVIEW_WEB:web.revision}});
  const dir = execFileSync('xcrun',['simctl','get_app_container',device,bundle,'data']).toString().trim()+'/Documents/'+run+'/';
  const waitFor = (file:string)=>expect.poll(()=>existsSync(dir+'failed')?'failed':existsSync(dir+file)?file:'waiting',
    {timeout:60000}).toBe(file);
  await waitFor('web');
  const issued = await request.post('/v1/agent-grants',{headers,data:{product_id:product}});
  expect(issued.status()).toBe(201);
  const agent = {...headers,Authorization:'Bearer '+(await issued.json()).token};
  async function draft(description:string) {
    const result = await request.post('/v1/agent/description-drafts',{headers:agent,data:{product_id:product,description}});
    expect(result.status()).toBe(201);
    return latest();
  }
  const mobile = await draft('Hand-poured in small batches.');
  expect(mobile.previous_copy).toBe(web.proposed_copy);
  await submit(mobile,401,{},agent);
  writeFileSync(dir+'draft','');
  await waitFor('preview');
  await button('Refresh activity').click();
  await expect(card).toContainText(mobile.revision);
  execFileSync('xcrun',['simctl','io',device,'screenshot',evidence+'-ios.png']);
  writeFileSync(dir+'approve','');
  await waitFor('done');
  await button('Refresh activity').click();
  await expect(card).toContainText('Approved · Simulation complete');
  const result = await latest();
  expect(result.policy).toBe(web.policy);
  expect(result.reviewer).toBe(receipt.reviewer);
  expect(result.request_id).not.toBe(receipt.request_id);
  expect(await submit(mobile,200)).toEqual(result);
  console.log('Mobile receipt',result.request_id);
  const over = await draft('A second preview would exceed this grant.');
  expect(over.status).toBe('budget_exhausted');
  await submit(over,429);
  expect((await latest()).previous_copy).toBe(mobile.proposed_copy);
});
