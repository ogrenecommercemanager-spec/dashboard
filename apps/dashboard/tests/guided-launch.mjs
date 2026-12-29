import {expect} from '@playwright/test';
import {once} from 'node:events';
import {randomUUID} from 'node:crypto';
async function signal(action){
  const ack=once(process,'message');
  process.send(action);
  expect((await ack)[0]).toBe('done');
}
export async function exercise(page){
  const button=name=>page.getByRole('button',{name,exact:true});
  const launch=button('Simulate launch');
  const refresh=button('Refresh readiness');
  await expect(launch).toBeDisabled();
  await page.getByLabel('Contact email').fill('owner@cedar.test');
  await page.getByLabel('US shipping').fill('500');
  await page.getByLabel('Legal pages').check();
  await page.getByLabel('Tax settings').check();
  await button('Save launch settings').click();
  await page.getByText('Shipping · Ready').waitFor();
  await page.getByLabel('Existing test domain').fill('foreign.test');
  await button('Verify test DNS').click();
  await page.getByText(/Action blocked/).waitFor();
  await page.getByLabel('Existing test domain').fill('cedar.test');
  await button('Verify test DNS').click();
  await page.getByText('TLS · Ready').waitFor();
  await button('Connect simulated Stripe').click();
  await page.getByText(/Action blocked/).waitFor();
  await button('Connect simulated Stripe').click();
  await page.getByText(/Simulated redirect requested/).waitFor();
  await page.evaluate(()=>history.replaceState({},'','/?stripe=return'));
  await refresh.click();
  await expect(launch).toBeDisabled();
  await signal('ready');
  await refresh.click();
  await expect(launch).toBeEnabled();
  await signal('expire');
  await launch.click();
  await page.getByText(/Action blocked/).waitFor();
  await refresh.click();
  await page.getByText('TLS · Required').waitFor();
  await signal('restore');
  await refresh.click();
  await launch.click();
  const check=button('Check test checkout');
  await check.click();
  await page.getByText(/Simulation eligible/).waitFor();
  const request=page.waitForRequest(r=>r.url().endsWith('/v1/onboarding/launch'));
  await refresh.click();
  const headers=await (await request).allHeaders();
  const denied=await page.request.post('http://127.0.0.1:15173/v1/checkout',{headers:{authorization:headers.authorization,'x-business-id':headers['x-business-id']},data:{order_id:randomUUID()}});
  expect(denied.status()).toBe(409);
  if(process.env.PILOT_DEVICE){
    const purchase=button('Rehearse test purchase');
    await purchase.click();
    await page.getByText(/Action blocked/).waitFor();
    await purchase.click();
    await page.getByText(/Simulated payment recorded/).waitFor();
    const replay=await page.request.post('http://127.0.0.1:15173/v1/onboarding/launch',{
      headers:{authorization:headers.authorization,'x-business-id':headers['x-business-id']},
      data:{action:'rehearse',legal:false,contact:'',tax:false,shipping:0}});
    expect(replay.status()).toBe(200);
    expect((await replay.json()).rehearsal_payment).toBeTruthy();
  }
  await signal('restrict');
  await check.click();
  await page.getByText(/Action blocked/).waitFor();
  await refresh.click();
  await page.getByText('Stripe · Required').waitFor();
  await expect(check).toBeDisabled();
  if(process.env.PILOT_DEVICE){
    await page.getByText('Support summary',{exact:true}).click();
    await expect(page.locator('details')).toContainText('Stripe needs attention');
    await expect(page.locator('details')).toContainText('3 attempts');
    await expect(page.locator('details')).toContainText('Mock generation units · 1');
    const download=page.waitForEvent('download');
    await page.getByText('Download support summary').click();
    const text=await (await (await download).createReadStream()).toArray();
    const report=Buffer.concat(text).toString();
    expect(report).toContain('Stripe needs attention');
    expect(report).toMatch(/Preview request · [0-9a-f-]{36} · 3 attempts/);
    expect(report).not.toMatch(/@|cedar\.test|Bearer|https?:|acct_/);
    console.log(report);
  }
  console.log('Launch gates passed, stale launch and stale checkout denied');
}
