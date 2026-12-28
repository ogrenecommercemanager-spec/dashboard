import {test,expect} from '@playwright/test';
test.use({trace:'off',video:'off',screenshot:'off'});
test('owner can recover enrollment and inspect monthly receipts',async({page,baseURL})=>{
  const {RENEW_EMAIL,RENEW_PASSWORD,RENEW_STAGE,RENEW_YEAR}=process.env;
  test.skip(!RENEW_EMAIL || baseURL!=='http://127.0.0.1:15142','run check_connect.py --renewals');
  await page.goto('/');
  await page.getByLabel('Email',{exact:true}).fill(RENEW_EMAIL!);
  await page.getByLabel('Password').fill(RENEW_PASSWORD!);
  await page.getByRole('button',{name:'Sign in',exact:true}).click();
  const panel=page.getByRole('region',{name:'Monthly billing'});
  if(RENEW_STAGE==='confirm'){
    page.once('dialog',dialog=>dialog.accept());
    await panel.getByRole('button',{name:'Retry confirmation'}).click();
    await expect(panel.getByText(/Scheduled · \$10.00 monthly/)).toBeVisible();
    await expect(panel.getByText('No payments recorded.')).toBeVisible();
  }else if(RENEW_STAGE==='failed'){
    await expect(panel.getByRole('alert')).toContainText('Monthly payment failed');
    await expect(panel.getByRole('listitem')).toHaveCount(2);
  }else{
    const rows=panel.getByRole('listitem');
    await expect(rows).toHaveCount(2);
    await expect(rows.first()).toContainText('Paid '+RENEW_YEAR+'-02-28 UTC');
    await expect(rows.last()).toContainText('Paid '+RENEW_YEAR+'-01-31 UTC');
    await expect(panel.getByText(/31 Mar/)).toBeVisible();
  }
});
