import { test, expect } from '@playwright/test';

test.use({ trace: 'off', video: 'off', screenshot: 'off' });
test('owner onboarding and account isolation', async ({ page }) => {
  test.skip(process.env.OWNER_TEST !== '1', 'requires isolated Auth emulator');
  const duplicateKeys: string[] = [];
  page.on('console', msg => {
    if (/same key/i.test(msg.text())) duplicateKeys.push(msg.type());
  });
  await page.setViewportSize({width: 390, height: 844});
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
    const price = page.getByLabel('Price (USD)');
    await expect(price).toHaveAttribute('inputmode', 'numeric');
    await price.focus();
    for (const [digit, amount] of [['1','0.01'],['2','0.12'],['3','1.23'],['5','12.35']]) {
      await price.press(digit);
      await expect(price).toHaveValue(amount);
    }
    await price.press('Backspace');
    await expect(price).toHaveValue('1.23');
    await price.press('5');
    await page.getByLabel('Slug').fill('sample');
    await page.getByRole('button', {name:'Create product'}).click();
    await expect(page.getByText('Product created.')).toBeVisible();
    await expect(price).toHaveValue('');
    await page.getByRole('button', {name:name + ' sample', exact:true}).click();
    await expect(price).toHaveValue('12.35');
    await price.selectText();
    await price.pressSequentially('99');
    await expect(price).toHaveValue('0.99');
    await page.getByRole('button', {name:'Cancel'}).click();
    await page.getByLabel('Quantity').fill('2');
    await page.getByRole('button', {name:'Create draft order'}).click();
    await expect(page.getByText('2 × ' + name + ' sample at USD 12.35 each')).toBeVisible();
    if (email === first) {
      await page.getByRole('button', {name:'Verify test email'}).click();
      await expect(page.getByRole('button', {name:'Join business'})).toBeEnabled();
      await page.getByRole('button', {name:'Refresh invitations'}).click();
      await expect(page.getByRole('heading', {name:'Products',exact:true})).toHaveCount(1);
      await expect(page.getByLabel('Product name')).toHaveCount(1);
      await expect(page.getByText('Draft saved')).toBeVisible();
      expect(duplicateKeys).toEqual([]);
    }
    await page.getByRole('button', {name:'Sign out'}).click();
    await expect(page.getByText(name + ' sample', {exact:true})).toHaveCount(0);
  }
  await enter(first, 'Sign in');
  await expect(page.getByText('Lake Studio sample', {exact:true})).toBeVisible();
  await expect(page.getByText(/Hill Studio/)).toHaveCount(0);
});
