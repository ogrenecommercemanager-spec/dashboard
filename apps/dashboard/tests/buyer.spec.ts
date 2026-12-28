import {writeFileSync} from 'node:fs';
import {test, expect} from '@playwright/test';

test.use({trace:'off',video:'off',screenshot:'off'});
test('single item checkout shows discounted fee separately and waits for a signed payment',async ({page,baseURL})=>{
  test.skip(!process.env.BUYER_EMAIL || baseURL!=='http://127.0.0.1:15142','requires isolated checkout fixture');
  await page.goto('/?checkout=return');
  await page.getByLabel('Email',{exact:true}).fill(process.env.BUYER_EMAIL!);
  await page.getByLabel('Password').fill(process.env.BUYER_PASSWORD!);
  await page.getByRole('button',{name:'Sign in',exact:true}).click();
  await page.getByRole('button',{name:'Create draft order'}).click();
  const checkout=page.getByRole('region',{name:'Test checkout'});
  await checkout.getByRole('button',{name:'Prepare checkout'}).click();
  await expect(checkout.getByText('Buyer total $115.00')).toBeVisible();
  await expect(checkout.getByText(/OEM fee \$0.10 on \$100.00/)).toBeVisible();
  await expect(checkout.getByRole('link')).toHaveAttribute('href',/^https:\/\/checkout\.stripe\.com\//);
  await checkout.getByRole('button',{name:'Refresh payment'}).click();
  await expect(checkout.getByRole('button',{name:'Refresh payment'})).toBeEnabled();
  await expect(checkout.getByText(/Awaiting verified payment/)).toBeVisible();
  const url=await checkout.getByRole('link').getAttribute('href');
  writeFileSync(process.env.BUYER_MARKER!,new URL(url!).pathname.split('/').pop()!,{flag:'wx'});
  await expect(async()=>{
    if(await checkout.getByRole('button',{name:'Refresh payment'}).isVisible())
      await checkout.getByRole('button',{name:'Refresh payment'}).click();
    await expect(checkout.getByText('Paid · Payment verified')).toBeVisible({timeout:500});
  }).toPass({timeout:5000});
  await expect(checkout.getByRole('link')).toHaveCount(0);
  writeFileSync(process.env.BUYER_MARKER!+'.paid','ready',{flag:'wx'});
  await expect(async()=>{
    await checkout.getByRole('button',{name:'Refresh payment'}).click();
    await expect(checkout.getByText('Partially refunded · $15.00 returned · $100.00 remaining')).toBeVisible({timeout:500});
  }).toPass({timeout:8000});
  await expect(checkout.getByText(/Proportional OEM fee credit/)).toBeVisible();
  page.on('dialog',dialog=>dialog.accept());
  await checkout.getByLabel('Refund amount (USD)').fill('42.50');
  const partial=checkout.getByRole('button',{name:'Refund amount',exact:true});
  await partial.click();
  await expect(checkout.getByText(/Refund unconfirmed/)).toBeVisible();
  await partial.click();
  await expect(checkout.getByText(/57.50 returned/)).toBeVisible();
  await checkout.getByRole('button',{name:'Refund remaining balance'}).click();
  await expect(checkout.getByText('Fully refunded')).toBeVisible();
  await expect(checkout.getByText('Fulfillment canceled')).toBeVisible();
  await expect(checkout.getByText('1 of 1 units restocked')).toBeVisible();
  const id=(await page.getByText(/^Order ID:/).innerText()).split(': ')[1];
  await page.getByRole('button',{name:'New draft'}).click();
  await page.getByText('Manage a paid order or return').click();
  await page.getByLabel('Paid order ID').fill(id);
  await page.getByRole('button',{name:'Find paid order'}).click();
  await expect(checkout.getByText('Fulfillment canceled')).toBeVisible();
});
