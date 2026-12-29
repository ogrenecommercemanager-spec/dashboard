import {expect} from '@playwright/test';
export async function exercise(page){
  const create=page.getByText('Create private preview');
  const retry=page.getByText('Refresh private preview');
  for (const [button,expected] of [[create,'failed'],[retry,'failed'],[retry,'ready'],[retry,'ready']]){
    const response=page.waitForResponse(r=>r.url().endsWith('/v1/storefronts'));
    await button.click();
    const record=await (await response).json();
    expect(record.status).toBe(expected);
    console.log('Preview',record.repo_id,record.status);
    await page.getByText('Preview '+expected).waitFor();
  }
  const link=page.getByText('Open private preview');
  const url=new URL(await link.getAttribute('href'));
  const other=await page.context().browser().newPage({ignoreHTTPSErrors:true});
  expect((await other.goto(url.origin)).status()).toBe(403);
  expect((await other.goto(url.href+'x')).status()).toBe(403);
  const opened=page.waitForEvent('popup');
  await link.click();
  const shop=await opened;
  await expect(shop.getByRole('heading',{name:'Cedar Coast'})).toBeVisible();
  await expect(shop.getByText('Test checkout')).toHaveCount(0);
  expect((await other.goto(url.origin)).status()).toBe(403);
  console.log('Private listing visible only to authorized browser');
}
