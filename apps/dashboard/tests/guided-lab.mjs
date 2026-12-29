// Loopback fixture. Only the reviewed starter is copied. No merchant source is executed.
import {createServer as http} from 'node:http';
import {createServer as https} from 'node:https';
import {execFileSync,spawn} from 'node:child_process';
import {createHmac,randomUUID} from 'node:crypto';
import {once} from 'node:events';
import {realpathSync,mkdtempSync,readFileSync,writeFileSync,mkdirSync,renameSync,existsSync,readdirSync,symlinkSync,rmSync} from 'node:fs';
import {join,resolve} from 'node:path';
import {tmpdir} from 'node:os';
import assert from 'node:assert/strict';
import {build} from 'vite';
import {local,scan} from './preview-provider.mjs';

const root=mkdtempSync(join(tmpdir(),'guided-preview-'));
const capability=randomUUID();
const source=resolve(process.env.OEM_STARTER,'shop');
const api='http://127.0.0.1:18074';
const session=randomUUID();
const key=join(root,'key.pem'),cert=join(root,'cert.pem');
execFileSync('openssl',['req','-x509','-newkey','rsa:2048','-nodes','-days','1','-subj','/CN=*.localhost','-keyout',key,'-out',cert],{stdio:'ignore'});
const repos=join(root,'repos');
mkdirSync(repos,{mode:0o700});
const assets=new Map();
let attempts=0;
const preview=https({key:readFileSync(key),cert:readFileSync(cert)},async(req,res)=>{
  res.setHeader('Cache-Control','no-store');
  res.setHeader('Referrer-Policy','no-referrer');
  const record=assets.get(req.headers.host);
  if(!record||req.method!=='GET')return res.writeHead(403).end();
  const url=new URL(req.url,'https://'+req.headers.host);
  if(url.searchParams.has('sig')){
    const expires=Number(url.searchParams.get('expires'));
    const expected=createHmac('sha256',capability).update(record.repo_id+':'+expires).digest('hex');
    if(expires<=Date.now()/1000 || url.searchParams.get('sig')!==expected)return res.writeHead(403).end();
    const cookie=createHmac('sha256',session).update(record.repo_id).digest('hex');
    return res.writeHead(303,{Location:'/', 'Set-Cookie':'__Host-view='+cookie+'; Path=/; HttpOnly; Secure; SameSite=Lax; Max-Age=60'}).end();
  }
  const cookie=createHmac('sha256',session).update(record.repo_id).digest('hex');
  if(req.url==='/v1/storefront/product?store='+record.alias+'&sku=FIRST'){
    const response=await fetch(api+req.url);
    return res.writeHead(response.status,{'Content-Type':'application/json'}).end(await response.text());
  }
  if(req.headers.cookie!=='__Host-view='+cookie)return res.writeHead(403).end();
  const asset=record.files.get(url.pathname);
  if(!asset)return res.writeHead(404).end();
  res.writeHead(200,{'Content-Type':asset.type,'Content-Security-Policy':"default-src 'self'; object-src 'none'; frame-ancestors 'none'"}).end(asset.body);
});
preview.listen(0,'127.0.0.1');await once(preview,'listening');
const port=preview.address().port;
let tls=true;
const receipts=new Map();
let deliveries=0;
const domains=new Map();
const accountFile=join(root,'account');
const hook=randomUUID();
const adapter=http(async(req,res)=>{
  if(!['/build','/facts','/publish','/check','/rehearse'].includes(req.url)||req.method!=='POST'||req.headers.authorization!=='Bearer '+capability)return res.writeHead(403).end();
  try{
    const chunks=[];
    for await(const part of req)chunks.push(part);
    const record=JSON.parse(Buffer.concat(chunks));
    if(req.url==='/rehearse' && process.env.PILOT_DEVICE){
      const active=[...assets.values()].find(r=>r.business_id===record.business);
      assert.equal(active?.alias,'shop-'+record.order);
      assert.equal(record.amount,2350);
      if(!receipts.has(record.order))receipts.set(record.order,{...record,payment:randomUUID()});
      if(++deliveries===1)return res.destroy();
      return res.writeHead(200).end(JSON.stringify(receipts.get(record.order)));
    }
    if(req.url==='/facts'){
      const matches=record.host==='cedar.test';
      return res.writeHead(200).end(JSON.stringify({day:1,txt:matches?record.challenge:'',points_here:matches,https:matches,tls:tls?30:0}));
    }
    if(req.url==='/publish'){
      domains.set(record.business,record.primary);
      return res.writeHead(200).end();
    }
    if(req.url==='/check'){
      const active=[...assets.values()].find(r=>r.business_id===record.business);
      const smoke=!!active && active.files.has('/') && (await fetch(api+'/v1/storefront/product?store='+active.alias+'&sku=FIRST')).ok;
      return res.writeHead(200).end(JSON.stringify({tls:tls && record.host==='cedar.test' && domains.get(record.business)===record.host,smoke}));
    }
    assert.match(record.repo_id,/^[a-f0-9-]{36}$/);
    assert.equal(record.starter_version,'06.3');
    const alias=record.preview_domain.split('.')[0];
    assert.match(alias,/^shop-[a-f0-9-]{36}$/);
    assert.equal(record.preview_domain,alias+'.localhost:'+port);
    const site='https://'+record.preview_domain;
    if(++attempts===1)return res.writeHead(503).end();
    const target=join(repos,record.repo_id);
    let dir=target;
    const git=(...args)=>execFileSync('git',args,{cwd:dir,env:local,encoding:'utf8'}).trim();
    if(!existsSync(dir)){
      dir=mkdtempSync(join(root,'pending-'));
      git('init','-q','-b','main');
      for(const file of ['header.json','main.tsx','shop.css','index.html','storefront.generated.ts']){
        const bytes=readFileSync(join(source,file));
        scan(bytes,capability);
        writeFileSync(join(dir,file),bytes);
      }
      writeFileSync(join(dir,'public.json'),JSON.stringify({alias,site}));
      git('add','--','.');
      git('-c','user.name=Local fixture','-c','user.email=preview@example.invalid','commit','-qm','Starter 06.3');
      symlinkSync(join(source,'..','node_modules'),join(dir,'node_modules'),'dir');
      renameSync(dir,target);dir=target;
    }
    assert.equal(git('remote'),'');
    assert.equal(git('rev-list','--count','HEAD'),'1');
    assert.deepEqual(JSON.parse(git('show','HEAD:public.json')),{alias,site});
    assert.equal(git('diff','HEAD','--name-only'),'');
    const {output}=await build({root:realpathSync(dir),configFile:false,envDir:false,publicDir:false,build:{write:false},
      define:Object.fromEntries(Object.entries({STORE:alias,SKU:'FIRST',TITLE:'Cedar Studio',SITE:site,API:site,RELEASE_LAB:'0'})
      .map(([k,v])=>['import.meta.env.VITE_'+k,JSON.stringify(v)]))});
    const files=new Map();
    for(const item of output){
      const body=item.code??item.source;
      scan(body,capability);
      files.set(item.fileName==='index.html'?'/':'/'+item.fileName,{body,type:item.code?'text/javascript':item.fileName.endsWith('.css')?'text/css':'text/html'});
    }
    files.set('/candle.svg',{body:readFileSync('../../api/local/candle.png'),type:'image/png'});
    assets.set(record.preview_domain,{...record,files,alias});
    if(attempts===2){assets.clear();return res.destroy();}
    res.writeHead(201).end();
  }catch(e){console.error(e);res.writeHead(500).end();}
});
adapter.listen(0,'127.0.0.1');await once(adapter,'listening');
const adapterPort=adapter.address().port;
const server=spawn(process.env.OEM_BINARY,[],{stdio:'inherit',env:{PATH:local.PATH,DATABASE_URL:process.env.DATABASE_URL,APP_ENV:'local',OEM_STRIPE_CLI:resolve('tests/guided-stripe.py'),OEM_STRIPE_SANDBOX_CONFIG:accountFile,OEM_STRIPE_WEBHOOK_SECRET:hook,OEM_DASHBOARD_ORIGIN:'http://127.0.0.1:15173',OEM_FIREBASE_PROJECT:'demo-oem-031',PORT:'18074',OEM_DEMO_PREVIEW_SESSION:capability,OEM_DEMO_ADAPTER_PORT:String(adapterPort),OEM_DEMO_PREVIEW_PORT:String(port)}});
const vite=spawn('node_modules/.bin/vite',['--host','127.0.0.1','--port','15173','--strictPort'],{stdio:'inherit',env:{PATH:local.PATH,VITE_OWNER:'1',VITE_PILOT:process.env.PILOT_DEVICE?'1':'0',VITE_ONBOARDING:'1',OEM_API:api}});
try{
  assert.equal((await fetch('http://127.0.0.1:'+adapterPort+'/build',{method:'POST'})).status,403);
  for(let i=0;i<100;i++){
    if(server.exitCode!==null||server.signalCode)throw Error('API exited '+(server.signalCode??server.exitCode));
    if(await fetch('http://127.0.0.1:15173').then(r=>r.ok).catch(()=>false) && await fetch(api+'/readyz').then(r=>r.ok).catch(()=>false))break;
    await new Promise(resolve=>setTimeout(resolve,100));
  }
  const test=spawn(process.execPath,['tests/onboarding.mjs'],{stdio:['inherit','inherit','inherit','ipc'],env:{PATH:local.PATH,HOME:process.env.HOME,OEM_STARTER:process.env.OEM_STARTER,CATALOG_TEST:'1',PREVIEW_TEST:'1',LAUNCH_TEST:process.env.LAUNCH_TEST,PILOT_DEVICE:process.env.PILOT_DEVICE}});
  test.on('message',async command=>{
    if(command==='expire'||command==='restore'){tls=command==='restore';test.send('done');return;}
    if(command==='restrict')writeFileSync(accountFile+'.hold','1');
    const account=readFileSync(accountFile,'utf8');
    const event=JSON.stringify({object:'v2.core.event',type:'v1.account.updated',livemode:false,id:'evt_'+randomUUID(),related_object:{type:'account',id:account},context:account});
    const time=Math.floor(Date.now()/1000);
    const signature=createHmac('sha256',hook).update(time+'.'+event).digest('hex');
    const result=await fetch(api+'/v1/payments/webhooks',{method:'POST',body:event,headers:{'stripe-signature':'t='+time+',v1='+signature}});
    test.send(result.ok?'done':'failed');
  });
  assert.equal((await once(test,'exit'))[0],0);
  if(process.env.PILOT_DEVICE){
    assert.equal(receipts.size,1);assert.equal(deliveries,2);
    console.log('One simulated order and payment after two adapter deliveries');
  }
  assert.equal(attempts,3);
  assert.equal(readdirSync(repos).length,1);
  assert.equal(assets.size,1);
  console.log('One private repo, one active preview after three attempts');
}finally{
  server.kill();vite.kill();adapter.close();preview.close();
  rmSync(root,{recursive:true,force:true});
}
