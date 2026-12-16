import { test, expect } from '@playwright/test';

test.use({ trace: 'off', video: 'off', screenshot: 'off' });
test('invite both staff roles, verify recipient, edit catalog with limited rights', async ({ page }) => {
  test.skip(process.env.OWNER_TEST !== '1', 'requires the demo-oem-031 emulator');
  const password = crypto.randomUUID();
  async function register(email: string) {
    await page.getByLabel('Email', { exact: true }).fill(email);
    await page.getByLabel('Password').fill(password);
    await page.getByRole('button', { name: 'Create account' }).click();
    await expect(page.getByLabel('Business name')).toBeVisible();
  }
  const button = (name: string) => page.getByRole('button', { name, exact: true });
  await page.goto('/');
  const owner = crypto.randomUUID() + '@example.invalid';
  await register(owner);
  await page.getByLabel('Business name').fill('Studio');
  await button('Create business').click();
  await page.getByLabel('Product name').fill('Sage');
  await page.getByLabel('Slug').fill('sage');
  await page.getByLabel('Price (USD)').fill('7.25');
  await button('Create product').click();
  await expect(button('Sage')).toBeVisible();
  await expect(page.getByLabel('Price (USD)')).toHaveCSS('text-align', 'left');
  await page.getByLabel('Staff email').fill(owner.toUpperCase());
  await button('Create invitation').click();
  await expect(page.getByText('You cannot invite yourself.')).toBeVisible();
  await expect(page.getByLabel('Share this code')).toHaveCount(0);
  const invites = [];
  for (const role of ['employee', 'admin']) {
    const email = crypto.randomUUID() + '@example.invalid';
    await page.getByLabel('Staff email').fill(email);
    await page.getByLabel('Staff role').selectOption(role);
    await button('Create invitation').click();
    await expect(page.getByText(email, { exact: true })).toBeVisible();
    const code = await page.getByLabel('Share this code').inputValue();
    invites.push({ role, email, code });
  }
  for (const invite of invites) {
    await button('Sign out').click();
    await register(invite.email);
    await button('Verify test email').click();
    await page.getByLabel('Invitation code').fill(invite.code);
    await button('Join business').click();
    await expect(button('Sage')).toBeVisible();
    await expect(page.getByText(invite.email + ' · ' + invite.role)).toBeVisible();
    await button('Sage').click();
    await expect(page.getByRole('heading', { name: 'Agent access' })).toHaveCount(0);
    await expect(page.getByLabel('Price (USD)')).toHaveCount(0);
    await page.getByLabel('Slug').fill('sage-' + invite.role);
    await button('Save changes').click();
    await expect(page.getByText('Product updated.')).toBeVisible();
    await expect(button('Create draft order')).toHaveCount(invite.role === 'admin' ? 1 : 0);
    await expect(button('Create invitation')).toHaveCount(invite.role === 'admin' ? 1 : 0);
  }
});
