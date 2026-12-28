import { test, expect, type Page } from '@playwright/test';

test.use({ trace: 'off', video: 'off', screenshot: 'off' });

test('switch businesses without carrying over catalog, draft or permissions', async ({
  page,
  context,
}) => {
  test.skip(process.env.OWNER_TEST !== '1', 'requires local Auth emulator');
  const button = (tab: Page, name: string) => tab.getByRole('button', { name, exact: true });
  async function create(tab: Page, business: string, product: string, cents: string) {
    const email = crypto.randomUUID() + '@example.invalid';
    await tab.goto('/');
    await tab.getByLabel('Email', { exact: true }).fill(email);
    await tab.getByLabel('Password').fill(crypto.randomUUID());
    await button(tab, 'Create account').click();
    await tab.getByLabel('Business name').fill(business);
    await button(tab, 'Create business').click();
    await tab.getByLabel('Product name').fill(product);
    await tab.getByLabel('Slug').fill('candle');
    await tab.getByLabel('Price (USD)').fill(cents);
    await button(tab, 'Create product').click();
    await expect(button(tab, product)).toBeVisible();
    return email;
  }
  const email = await create(page, 'Lake', 'Pine', '1299');
  await button(page, 'Pine').click();
  await page.getByLabel('Product name').fill('White Pine');
  await button(page, 'Save changes').click();
  await expect(button(page, 'White Pine')).toBeVisible();
  const draft = button(page, 'Create draft order');
  await draft.click();
  const line = page.getByText('1 × White Pine at USD 12.99 each');
  await expect(line).toBeVisible();

  const other = await context.newPage();
  await create(other, 'Hill', 'Cedar', '799');
  await other.getByLabel('Staff email').fill(email);
  await button(other, 'Create invitation').click();
  const code = await other.getByLabel('Share this code').inputValue();
  await button(page, 'Verify test email').click();
  await page.getByLabel('Invitation code').fill(code);
  await button(page, 'Join business').click();
  await expect(button(page, 'Cedar')).toBeVisible();
  await expect(button(page, 'White Pine')).toHaveCount(0);
  await expect(line).toHaveCount(0);
  await expect(page.getByLabel('Price (USD)')).toHaveCount(0);
  await expect(draft).toHaveCount(0);
  await expect(page.getByRole("region", {name: "Payments"})).toHaveCount(0);
  await expect(page.getByRole("region", {name: "OEM pricing preview"})).toHaveCount(0);
  await expect(page.getByLabel('Staff email')).toHaveCount(0);

  await page.getByRole('combobox', { name: 'Business', exact: true }).selectOption({ label: 'Lake' });
  await expect(button(page, 'White Pine')).toBeVisible();
  await expect(button(page, 'Cedar')).toHaveCount(0);
  await expect(draft).toBeVisible();
  await expect(page.getByLabel('Price (USD)')).toBeVisible();
  await expect(page.getByLabel('Staff email')).toBeVisible();
});
