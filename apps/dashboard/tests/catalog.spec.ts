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
