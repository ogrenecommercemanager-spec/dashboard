import {test, expect} from '@playwright/test';

test.use({trace: 'off', video: 'off', screenshot: 'off'});
test('a Stripe return cannot enable an unconnected business', async ({page}) => {
  test.skip(process.env.OWNER_TEST !== '1', 'requires demo Auth');
  await page.goto('/?stripe=return');
  await page.getByLabel('Email', {exact:true}).fill(crypto.randomUUID() + '@example.invalid');
  await page.getByLabel('Password').fill(crypto.randomUUID());
  await page.getByRole('button', {name:'Create account'}).click();
  await page.getByLabel('Business name').fill('Test services');
  await page.getByRole('button', {name:'Create business'}).click();
  const payments = page.getByRole('region', {name:'Payments'});
  await expect(payments.getByText('Test data only.')).toBeVisible();
  await expect(payments.getByText('Not connected')).toBeVisible();
  await expect(payments.getByText(/Test checkout is disabled/)).toBeVisible();
  await expect(payments.getByRole('button', {name:'Connect Stripe'})).toBeEnabled();
  await payments.getByRole('button', {name:'Refresh payments'}).click();
  await expect(payments.getByText('Not connected')).toBeVisible();
  await expect(page.getByLabel('Product name')).toBeVisible();
});
