import { expect, test } from '@playwright/test';

test('local owners see only their catalog', async ({ page }) => {
  await page.goto('/');
  await page.getByRole('button', { name: 'Store A' }).click();
  await expect(page.getByRole('listitem')).toHaveText(['Cedar Candle']);
  await page.getByRole('button', { name: 'Store B' }).click();
  await expect(page.getByText('No products yet.')).toBeVisible();
  await expect(page.getByText('Cedar Candle')).toHaveCount(0);
});
