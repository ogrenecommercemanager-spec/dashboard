import { test, expect } from '@playwright/test';
import { createHmac, randomUUID } from 'node:crypto';
import { writeFile } from 'node:fs/promises';

// Only the private check_connect.py runner supplies this disposable provider.
test.use({trace:'off', video:'off', screenshot:'off', serviceWorkers:'block'});
test('owner can resume setup and see signed readiness loss and recovery', async ({page, context, request}) => {
  const store = process.env.OEM_TEST_PROVIDER_STATE;
  const secret = process.env.OEM_TEST_SIGNING_SECRET;
  test.skip(!store || !secret, 'run via check_connect.py --browser');
  const origin = 'http://127.0.0.1:15142';
  expect(process.env.PLAYWRIGHT_BASE_URL).toBe(origin);
  // Never send an onboarding request to Stripe. The fake CLI returns this exact URL.
  await context.route('https://**/*', route => route.request().url() === 'https://connect.stripe.com/fixture'
    ? route.fulfill({contentType:'text/html', body:'<p>Offline merchant setup</p>'})
    : route.abort());

  await page.goto('/');
  await page.getByLabel('Email', {exact:true}).fill(randomUUID() + '@example.invalid');
  await page.getByLabel('Password').fill(randomUUID());
  await page.getByRole('button', {name:'Create account'}).click();
  await page.getByLabel('Business name').fill('Offline merchant');
  const created = page.waitForResponse(r => r.url() === origin + '/v1/businesses' && r.status() === 201);
  await page.getByRole('button',{name:'Create business'}).click();
  const business = (await (await created).json()).id;
  const account = 'acct_oemsandbox' + business.replaceAll('-', '');
  const payments = page.getByRole('region',{name:'Payments'});
  const button = (name:string) => payments.getByRole('button',{name,exact:true});
  async function refresh(label:string) {
    const response = page.waitForResponse(r=>r.url()===origin+'/v1/stripe/status' && r.status()===200);
    await button('Refresh payments').click();
    await response;
    await expect(payments.getByText(label,{exact:true})).toBeVisible();
  }
  for (const label of ['Connect Stripe','Continue setup']) {
    const opening = page.waitForEvent('popup');
    await button(label).click();
    const popup = await opening;
    await expect(popup.getByText('Offline merchant setup')).toBeVisible();
    if (label === 'Continue setup') {
      await popup.goto(origin+'/?stripe=return');
      await expect(popup.getByText(/Return to your original dashboard/)).toBeVisible();
    }
    await popup.close();
    await refresh('Setup or verification pending');
    await expect(payments.getByText(/Test checkout is disabled/)).toBeVisible();
  }

  async function notify(state:string, label:string) {
    await writeFile(store!, state);
    const body = JSON.stringify({id:'evt_'+randomUUID(),object:'v2.core.event',livemode:false,
      type:'v2.core.account[configuration.merchant].capability_status_updated',
      related_object:{type:'v2.core.account',id:account}});
    const timestamp = Math.floor(Date.now()/1000);
    const signature = createHmac('sha256',secret!).update(timestamp+'.'+body).digest('hex');
    const response = await request.post('http://127.0.0.1:18042/v1/payments/webhooks',{
      headers:{'Stripe-Signature':'t='+timestamp+',v1='+signature},data:body
    });
    expect(response.status()).toBe(200);
    await refresh(label);
  }
  await notify('active','Ready for test payments');
  await expect(button('Continue setup')).toHaveCount(0);
  await notify('warning','Ready for test payments');
  await expect(payments.getByText(/Verify your bank account in Stripe.*05 Jan 2027/)).toBeVisible();
  await notify('payout','Stripe needs more information');
  await expect(payments.getByText(/Test checkout is disabled/)).toBeVisible();
  await notify('active','Ready for test payments');
  await expect(payments.getByText(/Verify your bank account/)).toHaveCount(0);
});
