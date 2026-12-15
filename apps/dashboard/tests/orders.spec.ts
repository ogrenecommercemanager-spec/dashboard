import { expect, test } from '@playwright/test';

test('a lost response can be retried after reload without a second order', async ({ page }) => {
  const keys: string[] = [];
  const ids: string[] = [];
  await page.route('**/v1/orders', async route => {
    keys.push(route.request().headers()['idempotency-key']);
    const response = await route.fetch();
    expect(response.status()).toBe(201);
    ids.push((await response.json()).id);
    if (ids.length === 1) await route.abort('failed');
    else await route.fulfill({ response });
  });
  await page.goto('/');
  await page.getByRole('button', { name: 'Store A' }).click();
  await page.getByLabel('Order product').selectOption({ label: 'Cedar Candle /cedar-candle' });
  await page.getByLabel('Quantity').fill('2');
  await page.getByRole('button', { name: 'Create draft order' }).click();
  await expect(page.getByRole('alert')).toContainText('Draft unconfirmed');
  await page.reload();
  await page.getByRole('button', { name: 'Store A' }).click();
  await page.getByRole('button', { name: 'Retry draft' }).click();
  await expect(page.getByText('2 × Cedar Candle at USD 18.00 each')).toBeVisible();
  await expect(page.getByText('Order ID: ' + ids[0])).toBeVisible();
  expect(keys[0]).toBeTruthy();
  expect(keys).toEqual([keys[0], keys[0]]);
  expect(ids).toEqual([ids[0], ids[0]]);
});
