import { expect, test } from '@playwright/test';

test('local owners see only their catalog', async ({ page }) => {
  await page.goto('/');
  await page.getByRole('button', { name: 'Store A' }).click();
  await expect(page.getByRole('button', { name: 'Cedar Candle', exact: true })).toBeVisible();
  await page.getByRole('button', { name: 'Store B' }).click();
  await expect(page.getByText('No products yet.')).toBeVisible();
  await expect(page.getByText('Cedar Candle')).toHaveCount(0);
});

test('owner creates, corrects a duplicate slug and persists edits', async ({ page }) => {
  const slug = 'sage-' + Date.now();
  const button = (name: string) => page.getByRole('button', { name, exact: true });
  await page.goto('/');
  await button('Store A').click();
  await page.getByLabel('Product name').fill(slug);
  await page.getByLabel('Slug').fill('cedar-candle');
  await button('Create product').click();
  await expect(page.getByRole('alert')).toHaveText('That slug is already in use in this store.');
  await page.getByLabel('Slug').fill(slug);
  await button('Create product').click();
  await button(slug).click();
  await page.getByLabel('Product name').fill('Edited ' + slug);
  await page.getByLabel('Slug').fill(slug + '-edited');
  await button('Save changes').click();
  await expect(page.getByRole('status')).toHaveText('Product updated.');
  await page.reload();
  await button('Store A').click();
  await button('Edited ' + slug).click();
  await expect(page.getByLabel('Slug')).toHaveValue(slug + '-edited');
  await button('Store B').click();
  await expect(page.getByText('No products yet.')).toBeVisible();
  await expect(button('Edited ' + slug)).toHaveCount(0);
});

test('load more follows the server cursor and clears on store change', async ({ page, request }) => {
  const slug = 'page-' + Date.now();
  const created = await request.post('/v1/products', {
    headers: { Authorization: 'Bearer fixture-a', 'X-Business-Id': '10000000-0000-4000-8000-000000000001' },
    data: { name: slug, slug },
  });
  expect(created.status()).toBe(201);
  // Exercise real page boundaries without seeding 26 products in other parallel tests.
  await page.route('**/v1/products?*', route => {
    const url = new URL(route.request().url());
    url.searchParams.set('limit', '1');
    return route.continue({ url: url.href });
  });
  await page.goto('/');
  const first = page.waitForResponse(r => r.url().includes('/v1/products?'));
  await page.getByRole('button', { name: 'Store A' }).click();
  const cursor = (await first).headers()['x-next-cursor'];
  expect(cursor).toBeTruthy();
  await expect(page.getByRole('listitem')).toHaveCount(1);
  const second = page.waitForRequest(r => new URL(r.url()).searchParams.get('cursor') === cursor);
  await page.getByRole('button', { name: 'Load more products' }).click();
  await second;
  await expect(page.getByRole('listitem')).toHaveCount(2);
  await page.getByRole('button', { name: 'Store B' }).click();
  await expect(page.getByText('No products yet.')).toBeVisible();
  await expect(page.getByRole('button', { name: 'Load more products' })).toHaveCount(0);
});
