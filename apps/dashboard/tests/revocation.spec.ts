import { test, expect, type Page } from '@playwright/test';

test.use({ trace: 'off', video: 'off', screenshot: 'off' });
test('change permissions and revoke access while a staff editor is open', async ({ page, context }) => {
  test.skip(process.env.OWNER_TEST !== '1', 'requires local Auth emulator');
  async function register(tab: Page, email: string) {
    await tab.goto('/');
    await tab.getByLabel('Email', { exact: true }).fill(email);
    await tab.getByLabel('Password').fill(crypto.randomUUID());
    await tab.getByRole('button', { name: 'Create account' }).click();
    await expect(tab.getByLabel('Business name')).toBeVisible();
  }
  const owner = (name: string) => page.getByRole('button', { name, exact: true });
  const editor = await context.newPage();
  const staff = (name: string) => editor.getByRole('button', { name, exact: true });
  const address = crypto.randomUUID() + '@example.invalid';
  await register(page, crypto.randomUUID() + '@example.invalid');
  await page.getByLabel('Business name').fill('Lake');
  await owner('Create business').click();
  await page.getByLabel('Product name').fill('Candle');
  await page.getByLabel('Slug').fill('candle');
  await page.getByLabel('Price (USD)').fill('1250');
  await owner('Create product').click();
  await page.getByLabel('Staff email').fill(address);
  await owner('Create invitation').click();
  await expect(page.getByLabel('Share this code')).toBeVisible();
  const code = await page.getByLabel('Share this code').inputValue();
  await register(editor, address);
  await staff('Verify test email').click();
  await editor.getByLabel('Invitation code').fill(code);
  await staff('Join business').click();
  await expect(staff('Candle')).toBeVisible();
  await owner('Refresh team').click();
  await owner('Make Admin').click();
  await owner('Confirm change').click();
  await expect(owner('Make Employee')).toBeVisible();
  await staff('Refresh access').click();
  await expect(staff('Create draft order')).toBeVisible();
  await owner('Make Employee').click();
  await owner('Confirm change').click();
  await expect(owner('Make Admin')).toBeVisible();
  await staff('Create draft order').click();
  await expect(editor.getByText(/Your access changed/)).toBeVisible();
  await expect(staff('Create draft order')).toHaveCount(0);
  await staff('Candle').click();
  await editor.getByLabel('Product name').fill('Denied');
  await owner('Remove access').click();
  await owner('Confirm removal').click();
  await expect(owner('Remove access')).toHaveCount(0);
  const denied = editor.waitForResponse(
    (r) => r.request().method() === 'PATCH' && r.url().includes('/v1/products/'),
  );
  await staff('Save changes').click();
  expect((await denied).status()).toBe(403);
  await expect(editor.getByText(/Your access changed/)).toBeVisible();
  await expect(editor.getByLabel('Business name')).toBeVisible();
  await expect(staff('Candle')).toHaveCount(0);
  await expect(editor.getByLabel('Product name')).toHaveCount(0);
  await expect(staff('Sign out')).toBeVisible();
  await expect(owner('Candle')).toBeVisible();
});
