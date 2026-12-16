import { test, expect } from '@playwright/test';

test.use({ trace: 'off', video: 'off', screenshot: 'off' });
test('owner onboarding and account isolation', async ({ page }) => {
  test.skip(process.env.OWNER_TEST !== '1', 'requires isolated Auth emulator');
  const password = crypto.randomUUID();
  const first = crypto.randomUUID() + '@example.invalid';
  async function enter(email: string, action: string) {
    await page.getByLabel('Email').fill(email);
    await page.getByLabel('Password').fill(password);
    await page.getByRole('button', {name: action, exact:true}).click();
  }
  await page.goto('/');
  for (const [email, name] of [[first, 'Lake Studio'], [crypto.randomUUID() + '@example.invalid', 'Hill Studio']]) {
    await enter(email, 'Create account');
    await expect(page.getByText('Lake Studio', {exact:true})).toHaveCount(0);
    await page.getByLabel('Business name').fill(name);
    const submit = page.getByRole('button', {name:'Create business'});
    if (email === first) {
      // Lose the response after commit. Retry must recover the original membership.
      await page.route('**/v1/businesses', async route => {
        const result = await route.fetch();
        expect(result.status()).toBe(201);
        await route.abort();
      }, {times:1});
      await submit.click();
      await expect(page.getByRole('alert')).toContainText('Please retry');
    }
    await submit.click();
    await expect(page.getByRole('heading', {name: name + ' catalog'})).toBeVisible();
    await expect(page.getByRole('combobox',{name:'Business',exact:true})).toHaveCount(0);
    await page.getByLabel('Product name').fill(name + ' sample');
    await page.getByLabel('Price (USD)').fill('12.35');
    await page.getByLabel('Slug').fill('sample');
    await page.getByRole('button', {name:'Create product'}).click();
    await expect(page.getByText('Product created.')).toBeVisible();
    await page.getByLabel('Quantity').fill('2');
    await page.getByRole('button', {name:'Create draft order'}).click();
    await expect(page.getByText('2 × ' + name + ' sample at USD 12.35 each')).toBeVisible();
    await page.getByRole('button', {name:'Sign out'}).click();
    await expect(page.getByText(name + ' sample', {exact:true})).toHaveCount(0);
  }
  await enter(first, 'Sign in');
  await expect(page.getByText('Lake Studio sample', {exact:true})).toBeVisible();
  await expect(page.getByText(/Hill Studio/)).toHaveCount(0);
});
