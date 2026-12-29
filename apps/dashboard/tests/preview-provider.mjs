// Synthetic provider. Only the reviewed starter files below are build inputs.
// No repository supplied by a user is fetched or executed.
import assert from 'node:assert/strict'
import {execFileSync} from 'node:child_process'
import {createHash} from 'node:crypto'
import {existsSync, mkdirSync, readFileSync, readdirSync, statSync, symlinkSync, writeFileSync} from 'node:fs'
import {join,extname} from 'node:path'

export const local = {PATH:process.env.PATH,GIT_CONFIG_NOSYSTEM:'1',GIT_CONFIG_GLOBAL:'/dev/null'}
const source = ['header.json','main.tsx','shop.css','index.html','build.mjs','storefront.generated.ts']
export function scan(data, capability=process.env.PREVIEW_SESSION) {
  const text = data.toString()
  assert(!/PRIVATE KEY|sk_(live|test)_|postgres(ql)?:\/\/|Bearer |fixture-[ab]|DATABASE_URL|X-Business-Id|PREVIEW_SESSION/i.test(text))
  assert(capability && !text.includes(capability))
}

export function prepare({root,shop,files,site},record,fail) {
  const alias = new Map([
    ['10000000-0000-4000-8000-000000000001','cedar'],
    ['10000000-0000-4000-8000-000000000002','birch']
  ]).get(record.business_id)
  assert(alias && /^[a-f0-9-]{36}$/.test(record.repo_id))
  assert.equal(record.starter_version,'06.3')
  assert.equal('https://' + record.preview_domain,site(alias))
  const repo = join(root,record.repo_id)
  const git = (...args) => execFileSync('git',args,{cwd:repo,env:local,encoding:'utf8'}).trim()
  const config = {PUBLIC_STORE:alias,PUBLIC_SITE:site(alias),PUBLIC_API_BASE_URL:site('api'),PUBLIC_RELEASE_LAB:['release','domains','recovery'].includes(process.argv[5]) ? '1' : '0'}
  if (!existsSync(repo)) {
    mkdirSync(repo,{mode:0o700})
    git('init','-q','-b','main')
    for (const name of source) writeFileSync(join(repo,name),readFileSync(join(shop,name)))
    for (const name of ['package.json','package-lock.json'])
      writeFileSync(join(repo,name),readFileSync(join(shop,'..',name)))
    writeFileSync(join(repo,'public.json'),JSON.stringify(config))
    writeFileSync(join(repo,'.gitignore'),'node_modules\ndist/\n')
    const extra=[]
    if (process.argv[5]==='recovery' && alias==='cedar') {
      // Only the isolated Cedar fixture contains the deliberately defective
      // display helper. Its sole input is a fixed, invented reference.
      const main=join(repo,'main.tsx')
      writeFileSync(main,"import {label} from './receipt-label'\n"+
        readFileSync(main,'utf8').replace('In your bag · {sku} × 1',
          "In your bag · {sku} × 1 <small data-reference>{label('DEMO-7421')}</small>"))
      writeFileSync(join(repo,'receipt-label.ts'),"export const label = (ref: string) => ref\n")
      extra.push('receipt-label.ts')
    }
    git('add','--',...source,...extra,'package.json','package-lock.json','public.json','.gitignore')
    for (const path of git('ls-files').split('\n')) scan(git('show',':'+path))
    git('-c','user.name=OEM fixture','-c','user.email=preview@example.invalid','commit','-qm','Starter '+record.starter_version)
    symlinkSync(join(shop,'..','node_modules'),join(repo,'node_modules'),'dir')
  }
  assert.equal(statSync(repo).mode & 0o077,0)
  assert.equal(git('remote'),'')
  assert.equal(git('status','--porcelain'),'')
  assert.equal(git('rev-list','--count','HEAD'),'1')
  for (const path of git('ls-files').split('\n')) scan(git('show','HEAD:'+path))
  const inputs = JSON.parse(git('show','HEAD:public.json'))
  assert.deepEqual(inputs,config)
  const commit = git('rev-parse','HEAD')
  if (fail) {
    // Exercise the real starter's host guard, leaving the checked-in inputs intact.
    assert.throws(() => execFileSync(process.execPath,['build.mjs'],{
      cwd:repo,env:{PATH:local.PATH,...inputs,PUBLIC_SITE:site('birch')},timeout:20000,stdio:'pipe'
    }), error => error.stderr?.toString().includes('Invalid local binding'))
    return {commit,ready:false}
  }
  const result = compile(repo,alias,inputs)
  files.set(site(alias),result.assets)
  return {commit,ready:true,hash:result.hash}
}

export function compile(repo,alias,inputs) {
  execFileSync(process.execPath,['build.mjs'],{cwd:repo,env:{PATH:local.PATH,...inputs},timeout:20000,stdio:'pipe'})
  const dir = join(repo,'dist',alias)
  const assets = new Map()
  const hash = createHash('sha256')
  for (const path of readdirSync(dir,{recursive:true}).sort()) {
    if (!extname(path)) continue
    assert(['.html','.css','.js','.svg'].includes(extname(path)))
    const bytes = readFileSync(join(dir,path))
    scan(bytes)
    assert(!bytes.includes(alias === 'cedar' ? 'Birch House' : 'Cedar Studio'))
    assets.set(path,bytes)
    hash.update(path).update(bytes)
  }
  assert(assets.has('index.html') && assets.has('candle.svg'))
  return {assets,hash:hash.digest('hex')}
}
