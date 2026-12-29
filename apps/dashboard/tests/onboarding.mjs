import {chromium, expect} from '@playwright/test';
import {randomUUID} from 'node:crypto';
import {mobile} from './pilot-mobile.mjs';
const started=Date.now();
let business;
const browser = await chromium.launch();
const origin=process.env.PREVIEW_TEST?'http://127.0.0.1:15173':process.env.CATALOG_TEST?'http://127.0.0.1:15172':'http://127.0.0.1:15171';
const login=randomUUID()+'@example.test';
const password=randomUUID();
async function device(create) {
  const page=await browser.newPage({ignoreHTTPSErrors:!!process.env.PREVIEW_TEST,viewport:{width:create?1100:390,height:850}});
  page.setDefaultTimeout(process.env.PILOT_DEVICE ? 60000 : 10000);
  page.on('response',r=>{
    if (r.url().includes('/v1/onboarding/')) console.log(new URL(r.url()).pathname,r.status(),r.headers()['x-request-id']);
  });
  await page.goto(origin);
  await page.getByLabel('Email').fill(login);
  await page.getByLabel('Password').fill(password);
  await page.getByRole('button',{name:create?'Create account':'Sign in'}).click();
  return page;
}
try {
  const first=await device(true);
  await first.getByText('Verify test email').click();
  await first.getByLabel('Business name').fill('Cedar Studio');
  await first.getByRole('checkbox').check();
  await first.route('**/v1/onboarding/start',async route=>{
    const response=await route.fetch();
    expect(response.status()).toBe(201);
    business=(await response.json()).id;
    console.log('Dropped committed response',response.headers()['x-request-id']);
    await route.abort();
  },{times:1});
  await first.getByText('Create business').click();
  await first.getByRole('alert').waitFor();
  await first.getByText('Create business').click();
  await first.getByText('Store profile').waitFor();
  await first.close();
  const next=await device(false);
  await next.getByText('Cedar Studio').waitFor();
  await next.getByLabel('Store time zone').selectOption('America/Chicago');
  await next.getByLabel('Example').fill('Warm wood tones');
  await next.getByText('Save profile').click();
  await next.getByText(/Profile saved · America\/Chicago/).waitFor();
  await next.close();
  const last=await device(false);
  await last.getByText(/Profile saved · America\/Chicago/).waitFor();
  console.log('Fresh sessions restored profile and catalog steps');
  if(process.env.CATALOG_TEST) await (await import("./draft-review.mjs")).review(last,origin,process.env.PILOT_DEVICE?async()=>{
    await mobile({stage:'catalog',business,email:login,password});
  }:undefined);
  if(process.env.PREVIEW_TEST) await (await import('./guided-preview.mjs')).exercise(last);
  if(process.env.LAUNCH_TEST) await (await import('./guided-launch.mjs')).exercise(last);
  if(process.env.PILOT_DEVICE){
    await mobile({stage:'rehearsed',business,email:login,password});
    const foreignEmail=randomUUID()+'@example.test';
    const stranger=await browser.newPage();
    await stranger.goto(origin);
    await stranger.getByLabel('Email').fill(foreignEmail);
    await stranger.getByLabel('Password').fill(password);
    await stranger.getByText('Create account').click();
    const observed=stranger.waitForRequest(r=>{
      if(!r.url().endsWith('/v1/businesses'))return false;
      const payload=r.headers().authorization?.split('.')[1];
      return payload && JSON.parse(Buffer.from(payload,'base64url').toString()).email_verified===true;
    });
    await stranger.getByText('Verify test email').click();
    await stranger.getByLabel('Business name').waitFor();
    const foreignToken=(await (await observed).allHeaders()).authorization;
    const denied=await stranger.request.get(origin+'/v1/onboarding/state',{headers:{authorization:foreignToken,'x-business-id':business}});
    expect(denied.status()).toBe(403);
    await mobile({stage:'foreign',business,email:foreignEmail,password});
    console.log('Automated elapsed seconds',Math.round((Date.now()-started)/1000));
  }
} finally {await browser.close();if(process.connected)process.disconnect();}
