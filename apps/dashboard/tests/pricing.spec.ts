import {test,expect,type Page} from '@playwright/test';

test.use({trace:'off',video:'off',screenshot:'off'});
test('only the opposite party can accept the latest proposal',async ({page,browser,baseURL})=>{
  const {TERMS_STORE,TERMS_OWNER,TERMS_REVIEWER,TERMS_PASSWORD}=process.env;
  test.skip(!TERMS_STORE || baseURL!=='http://127.0.0.1:15142','use check_pricing.py --browser');
  async function login(tab:Page,email:string,path:string) {
    await tab.goto(baseURL+path);
    await tab.getByLabel('Email',{exact:true}).fill(email);
    await tab.getByLabel('Password').fill(TERMS_PASSWORD!);
    await tab.getByRole('button',{name:'Sign in',exact:true}).click();
    return tab.getByRole('region',{name:'Plan review'});
  }
  const owner=await login(page,TERMS_OWNER!,'/');
  const billing=owner.getByRole('region',{name:'OEM billing'});
  await billing.getByRole('button',{name:'Set up test card'}).click();
  await expect(billing.getByRole('link')).toHaveAttribute('href',/^https:\/\/checkout\.stripe\.com\//);
  await expect(billing.getByText(/payment method saved/)).toHaveCount(0);
  await billing.getByRole('button',{name:'Verify saved card'}).click();
  await expect(billing.getByText(/Test payment method saved/)).toBeVisible();
  await owner.getByRole('button',{name:'Request $10 per month'}).click();
  await expect(owner.getByText(/Waiting for OEM/)).toBeVisible();
  const other=await browser.newPage();
  try {
    const operator=await login(other,TERMS_REVIEWER!,'/?review='+TERMS_STORE);
    await operator.getByRole('button',{name:/Counter with 0.1%/}).click();
    await expect(operator.getByText(/Waiting for the owner/)).toBeVisible();
    await expect(operator.getByRole('button',{name:/Accept/})).toHaveCount(0);
    await owner.getByRole('button',{name:'Refresh terms'}).click();
    await expect(owner.getByText(/Current terms.*plus/)).toBeVisible();
    await owner.getByRole('button',{name:'Accept proposal #12'}).click();
    await expect(owner.getByText(/Current terms · 0.1%/)).toBeVisible();
    await operator.getByRole('button',{name:'Refresh terms'}).click();
    await expect(operator.getByText(/Current terms · 0.1%/)).toBeVisible();
    await expect(billing).toHaveCount(0);
    const end=owner.locator('time');
    const previous=await end.getAttribute('datetime');
    await expect(owner.getByLabel('Additional trial days')).toHaveCount(0);
    await operator.getByLabel('Additional trial days').fill('3');
    other.once('dialog',dialog=>dialog.accept());
    await operator.getByRole('button',{name:'Extend trial'}).click();
    await expect.poll(async()=>Date.parse((await operator.locator('time').getAttribute('datetime'))!))
      .toBe(Date.parse(previous!)+3*86400000);
    await owner.getByRole('button',{name:'Refresh terms'}).click();
    await expect(end).toHaveAttribute('datetime',(await operator.locator('time').getAttribute('datetime'))!);
  } finally {await other.close()}
});
