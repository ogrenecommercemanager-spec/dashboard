import { test, expect } from '@playwright/test';
import { pathToFileURL } from 'node:url';

test.use({ trace: 'off', video: 'off', screenshot: 'off' });
test('trace a duplicate slug from the store to the private operator snapshot', async ({
  page,
  browser,
  context,
}) => {
  const file = process.env.OEM_OPERATOR_FILE;
  test.skip(!file || process.env.OWNER_TEST !== '1', 'requires local operator collector and emulator');
  const button = (name: string) => page.getByRole('button', { name, exact: true });
  await page.goto('/');
  await context.grantPermissions(['clipboard-read', 'clipboard-write']);
  await page.getByLabel('Email', { exact: true }).fill(crypto.randomUUID() + '@example.invalid');
  await page.getByLabel('Password').fill(crypto.randomUUID());
  await button('Create account').click();
  await page.getByLabel('Business name').fill('Local diagnostics test');
  const creation = page.waitForResponse(
    (r) => r.url().endsWith('/v1/businesses') && r.request().method() === 'POST',
  );
  await button('Create business').click();
  const business = await (await creation).json();
  for (const name of ['Original', 'Private canary 38']) {
    await page.getByLabel('Product name').fill(name);
    await page.getByLabel('Slug').fill('candle');
    await button('Create product').click();
    if (name === 'Original') await expect(button(name)).toBeVisible();
  }
  await expect(page.getByRole('alert')).toContainText('already in use');
  await button('Copy request ID').click();
  await expect(button('Copied')).toBeVisible();
  const id = await page.evaluate(() => navigator.clipboard.readText());
  expect(id).toMatch(/^[a-f0-9-]{36}$/);
  const start = Date.now();
  const ops = await browser.newPage({ viewport: { width: 1360, height: 940 } });
  await ops.goto(pathToFileURL(file!).href);
  await ops.getByRole('button', { name: 'Requests', exact: true }).click();
  await ops.getByLabel('Filter requests').fill(id);
  const row = ops.getByRole('row').filter({ hasText: id.slice(0, 8) });
  await expect(row.getByText('Local diagnostics test', { exact: true })).toBeVisible({ timeout: 12000 });
  await expect(row.getByText(business.id, { exact: true })).toBeVisible();
  await expect(row.getByRole('cell').first()).toHaveText(/^\d{2}\/\d{2}\/\d{4} \d{2}:\d{2}:\d{2}$/);
  await ops.getByRole('button', { name: id.slice(0, 8), exact: true }).click({ timeout: 12000 });
  const details = ops.getByRole('dialog');
  await expect(details).toContainText('DUPLICATE_SLUG');
  await expect(details).toContainText('POST /v1/products');
  await expect(details).toContainText('catalog.edit');
  await expect(details).toContainText(business.name);
  await expect(details).toContainText(business.id);
  await expect(details).toContainText(id);
  await expect(details).not.toContainText('Private canary');
  console.log('Request lookup in ms', Date.now() - start);
  await ops.close();
});
