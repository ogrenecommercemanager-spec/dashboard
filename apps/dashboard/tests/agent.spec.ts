import { test, expect } from '@playwright/test';

test.use({ trace: 'off', screenshot: 'off', video: 'off' });
test('owner delegates one description, pauses, resumes and revokes', async ({ page }) => {
  test.skip(process.env.OWNER_TEST !== '1', 'requires local Auth emulator');
  const button = (name: string) => page.getByRole('button', { name, exact: true });
  await page.goto('/');
  await page.getByLabel('Email', { exact: true }).fill(crypto.randomUUID() + '@example.invalid');
  await page.getByLabel('Password').fill(crypto.randomUUID());
  await button('Create account').click();
  await page.getByLabel('Business name').fill('Studio');
  await button('Create business').click();
  await page.getByLabel('Product name').fill('Cedar Candle');
  await page.getByLabel('Slug').fill('cedar');
  await page.getByLabel('Price (USD)').fill('1299');
  await button('Create product').click();
  await button('Allow description drafts').click();
  await expect(button('Run test agent')).toBeEnabled();
  await button('Run test agent').click();
  await expect(page.getByText('Draft saved for review', { exact: true })).toBeVisible();
  await expect(page.getByText(/2 drafts left/)).toBeVisible();
  await button('Pause agents').click();
  await expect(button('Run test agent')).toBeDisabled();
  await expect(button('Create draft order')).toBeEnabled();
  await button('Resume agents').click();
  await expect(button('Run test agent')).toBeEnabled();
  await button('Revoke access').click();
  await expect(button('Run test agent')).toHaveCount(0);
  await expect(page.getByText('Access revoked', { exact: true })).toBeVisible();
  await button('Allow description drafts').click();
  for (let left = 2; left >= 0; left--) {
    await button('Run test agent').click();
    if (left) await expect(page.getByText(new RegExp(left + ' drafts? left'))).toBeVisible();
  }
  await expect(page.getByText(/All three drafts saved/)).toBeVisible();
  await expect(button('Run test agent')).toHaveCount(0);
  await expect(page.getByText(/USD 12.99/)).toBeVisible();
});
