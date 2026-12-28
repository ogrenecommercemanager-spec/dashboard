import {test, expect} from '@playwright/test';
import {randomUUID} from 'node:crypto';

test('owner can compare costs without accepting an offer or linking Stripe',async ({page})=>{
  test.skip(process.env.OWNER_TEST!=='1','requires demo Auth');
  await page.goto('/');
  await page.getByLabel('Email',{exact:true}).fill(randomUUID()+'@example.invalid');
  await page.getByLabel('Password').fill(randomUUID());
  await page.getByRole('button',{name:'Create account'}).click();
  await page.getByLabel('Business name').fill('Preview shop');
  await page.getByRole('button',{name:'Create business'}).click();
  const preview = page.getByRole('region',{name:'OEM pricing preview'});
  await expect(preview.getByText('$10.00',{exact:true})).toBeVisible();
  await expect(preview.getByText(/0.1%/)).toHaveCount(0);
  await expect(preview.getByText('Changing plans requires approval.')).toBeVisible();
  await expect(preview.getByText(/Your current terms stay in place/)).toBeVisible();
  const mode=preview.getByLabel('Example site');
  await mode.selectOption('store');
  await expect(preview.getByText('$0.10',{exact:true})).toBeVisible();
  const input=preview.getByLabel('Eligible monthly sales in USD');
  await input.fill('10000');
  await expect(preview.getByText('$10.00',{exact:true})).toHaveCount(2);
  await input.fill('0');
  await expect(preview.getByText('$0.00',{exact:true})).toBeVisible();
  for (const value of ['-1','1.234','1e3','']) {
    await input.fill(value);
    await expect(preview.getByRole('alert')).toBeVisible();
  }
  await mode.selectOption('site');
  await expect(input).toHaveCount(0);
  await expect(preview.getByText(/0.1%/)).toHaveCount(0);
  await expect(preview.getByRole('button')).toHaveCount(0);
  const review=page.getByRole('region',{name:'Plan review'});
  await expect(review.getByText(/No agreement yet/)).toBeVisible();
  await mode.selectOption('store');
  await expect(review.getByText(/0.1%/)).toHaveCount(0);
  await review.getByRole('button',{name:'Request $10 per month'}).click();
  await expect(review.getByText(/Waiting for OEM/)).toBeVisible();
  await expect(review.getByRole('button',{name:/Accept|Request|Counter/})).toHaveCount(0);
  await review.getByRole('button',{name:'Refresh terms'}).click();
  await expect(review.getByText(/Waiting for OEM/)).toBeVisible();
  await expect(review.getByText(/No agreement yet/)).toBeVisible();
});
