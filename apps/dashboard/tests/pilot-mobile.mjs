import {execFileSync} from 'node:child_process';
import {existsSync,readFileSync,writeFileSync,unlinkSync} from 'node:fs';
import {join} from 'node:path';
import {setTimeout as wait} from 'node:timers/promises';
import assert from 'node:assert/strict';

export async function mobile(fixture){
  const id='local.oem.catalog.onboarding';
  const device=process.env.PILOT_DEVICE;
  const sim=(...args)=>execFileSync('xcrun',['simctl',...args],{encoding:'utf8',timeout:60000}).trim();
  const dir=join(sim('get_app_container',device,id,'data'),'Documents');
  const input=join(dir,'onboarding.json');
  const result=join(dir,'onboarding-result');
  if(existsSync(result))unlinkSync(result);
  writeFileSync(input,JSON.stringify(fixture),{mode:0o600,flag:'wx'});
  try{
    sim('launch','--terminate-running-process',device,id);
    for(let i=0;i<300&&!existsSync(result);i++)await wait(200);
    assert.ok(existsSync(result),'Timed out waiting for iOS '+fixture.stage);
    assert.equal(readFileSync(result,'utf8'),'passed');
    console.log('iOS passed',fixture.stage);
  }finally{
    if(existsSync(input))unlinkSync(input);
  }
}
