import {test,expect} from '@playwright/test';

test.use({trace:'off',video:'off',screenshot:'off'});
test('owner sees only merchant amounts and assigned operator reconciles earnings',async({browser,baseURL})=>{
  const {REPORT_OWNER,REPORT_OPERATOR,REPORT_PASSWORD,REPORT_BUSINESS,REPORT_MONTH}=process.env;
  test.skip(!REPORT_OPERATOR || baseURL!=='http://127.0.0.1:15142','use check_connect.py --checkout');
  for(const operator of [false,true]){
    const page=await browser.newPage();
    await page.goto(baseURL+(operator?'/?review='+REPORT_BUSINESS:'/'));
    await page.getByLabel('Email',{exact:true}).fill((operator?REPORT_OPERATOR:REPORT_OWNER)!);
    await page.getByLabel('Password').fill(REPORT_PASSWORD!);
    await page.getByRole('button',{name:'Sign in',exact:true}).click();
    const panel=page.getByRole('region',{name:'Monthly statement'});
    await panel.getByLabel('Statement month').fill(REPORT_MONTH!);
    await panel.getByRole('button',{name:'View statement'}).click();
    await expect(panel.getByText('−$12.00')).toBeVisible();
    await expect(panel.getByText('$230.00',{exact:true})).toHaveCount(2);
    await expect(panel.getByText('OEM costs')).toHaveCount(operator?1:0);
    await expect(panel.getByText('$8.75',{exact:true})).toHaveCount(operator?1:0);
    const transfer=page.getByRole('region',{name:'Merchant transfer'});
    await expect(transfer).toHaveCount(operator?1:0);
    if(operator){
      page.on('dialog',d=>d.accept());
      await transfer.getByLabel('Transfer amount (USD)').fill('3.25');
      await transfer.getByLabel('Internal reason').fill('Service adjustment');
      const button=transfer.getByRole('button',{name:'Review transfer'});
      await button.click();
      await expect(transfer.getByRole('alert')).toBeVisible();
      await button.click();
      await expect(transfer.getByRole('status')).toContainText('3.25 transferred');
    }
    await page.close();
  }
});
