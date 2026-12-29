// Trusted, local-only promotion controller. No Git checkout, shell or cloud access.
import {createHash,randomUUID} from 'node:crypto'
import {appendFileSync} from 'node:fs'
import assert from 'node:assert/strict'

export function digest(assets) {
  const hash = createHash('sha256')
  for (const name of [...assets.keys()].sort()) {
    const bytes = assets.get(name)
    hash.update(JSON.stringify([name,bytes.length])).update(bytes)
  }
  return hash.digest('hex')
}

export function headerPolicy(paths,header) {
  assert.deepEqual(paths,['header.json'],'only header.json may change')
  assert.deepEqual(Object.keys(header).sort(),['link','style'],'unrecognized header fields')
  assert(['classic','botanical'].includes(header.style),'invalid style')
  assert(typeof header.link === 'string' && /^[A-Za-z ]{1,18}$/.test(header.link),'invalid header text')
}

export const stages = ['preview','staging','simulation']
export function controller({record,alias,site,files,bindings,audit,actor}) {
  const targets = stages.map((stage,index) => {
    const suffix = index ? '-' + stage : ''
    return {stage,url:site(alias+suffix),api:site('api'+suffix)}
  })
  assert.equal('https://' + record.preview_domain,targets[0].url)
  let promoting = false
  const active = new Map()
  const healthy = []
  const failed = new Set()
  const blocked = new Set()
  let approved, maintenance = false
  const live = targets.at(-1)
  const safe = release => release && !failed.has(release.digest) && !blocked.has(release.starter)
  const history = new Map()
  const write = event => appendFileSync(audit,JSON.stringify({
    time:new Date().toISOString(),request_id:randomUUID(),actor,...event
  })+'\n')
  const clone = assets => new Map([...assets].map(([path,bytes]) => [path,Buffer.from(bytes)]))
  function bind(target,release) {
    const snapshot = history.get(release)
    assert.equal(digest(snapshot),release.digest,'corrupt release')
    files.set(target.url,clone(snapshot))
    bindings.set(target.url,target.api)
  }
  function register(candidate) {
    assert.equal(candidate.business_id,record.business_id,'business mismatch')
    assert.equal(candidate.repo_id,record.repo_id,'repository mismatch')
    if (candidate.starter_version !== record.starter_version) {
      assert(approved && candidate.starter_version === approved.version &&
        candidate.commit === approved.commit && candidate.digest === approved.digest,'unapproved upgrade')
    }
    assert(!blocked.has(candidate.starter_version),'blocked starter')
    assert.match(candidate.commit,/^[0-9a-f]{40}$/)
    assert.equal(digest(candidate.assets),candidate.digest,'digest mismatch')
    for (const check of ['source','build','scan']) assert.equal(candidate.checks[check],true,check+' failed')
    const release = Object.freeze({id:randomUUID(),business:record.business_id,repo:record.repo_id,
      starter:candidate.starter_version,commit:candidate.commit,digest:candidate.digest})
    history.set(release,clone(candidate.assets))
    write({action:'register',release,checks:candidate.checks,targets})
    return release
  }
  async function promote(release,stage,verify) {
    assert(!promoting,'promotion already running')
    const index = stages.indexOf(stage)
    assert(index >= 0 && history.has(release),'unknown release')
    assert(safe(release),'unsafe release')
    assert(index === 0 || active.get(stages[index-1]) === release,'previous stage required')
    const target = targets[index]
    const prior = active.get(stage)
    promoting = true
    try {
      bind(target,release)
      const checks = await verify(target,release)
      assert(checks?.request && checks.header && checks.mobile && checks.keyboard && checks.metadata && checks.csp)
      assert.equal(digest(files.get(target.url)),release.digest)
      write({action:'activate',target,release,prior:prior?.id,checks})
      active.set(stage,release)
      if (stage === live.stage) {
        healthy.push(release)
        maintenance = false
      }
    } catch (error) {
      if (safe(prior)) bind(target,prior)
      else { files.delete(target.url); bindings.delete(target.url); active.delete(stage) }
      write({action:'reject',target,release,prior:prior?.id,checks:{browser:false}})
      throw error
    } finally { promoting = false }
  }
  // Only a trusted advisory can change the upgrade gate. The merchant's
  // regular update preference cannot unblock an affected starter.
  function advisory({version,issue,deferred}) {
    assert(!promoting && version === record.starter_version)
    blocked.add(version)
    const affected = [...history.keys()].filter(r => r.starter===version).map(r=>r.id)
    write({action:'critical-remediation-required',business:record.business_id,version,issue,deferred,affected})
    return affected
  }
  function approvePatch({version,commit,digest,reviewed,optedIn,regressionPassed}) {
    assert(!promoting && blocked.has(record.starter_version),'no matching advisory')
    assert(reviewed && optedIn && regressionPassed,'patch review required')
    assert(!blocked.has(version) && !failed.has(digest) &&
      ![...history.keys()].some(r => blocked.has(r.starter) && r.digest===digest),
      'cannot relabel unsafe artifact')
    approved = Object.freeze({version,commit,digest})
    write({action:'approve-patch',business:record.business_id,approved})
  }
  function unavailable() {
    maintenance = true
    files.delete(live.url)
    bindings.delete(live.url)
    write({action:'maintenance',target:live,release:active.get(live.stage)})
  }
  function previous() {
    const current = active.get(live.stage)
    return healthy.findLast(r => safe(r) && r.id!==current?.id && r.digest!==current?.digest)
  }
  function status() {
    const current=active.get(live.stage)
    assert(current,'no deployed release')
    return {business_id:record.business_id,current_id:current.id,restore_id:previous()?.id ?? '',
      starter_version:current.starter,digest:current.digest,
      status:maintenance?'maintenance':failed.has(current.digest)?'unhealthy':'healthy'}
  }
  function healthFailure(id) {
    assert(!promoting && id===active.get(live.stage)?.id,'stale health event')
    failed.add(active.get(live.stage).digest)
    write({action:'unhealthy',release:active.get(live.stage),target:live})
    if (!previous()) unavailable()
  }
  async function restore(request,verify,requestId) {
    const current=active.get(live.stage)
    const fallback=previous()
    assert(!promoting && current && failed.has(current.digest) && fallback &&
      request.current_id===current.id && request.restore_id===fallback.id,'recovery conflict')
    promoting=true
    const start=performance.now()
    try {
      bind(live,fallback)
      const checks=await verify(live,fallback)
      assert(checks?.request && checks.header && checks.mobile && checks.keyboard &&
        checks.metadata && checks.csp && checks.checkout,'incomplete recovery checks')
      assert.equal(digest(files.get(live.url)),fallback.digest)
      assert.equal(bindings.get(live.url),live.api)
      active.set(live.stage,fallback)
      maintenance=false
      write({action:'restore',request_id:requestId,release:fallback,prior:current.id,target:live,checks,
        elapsed_ms:Math.ceil(performance.now()-start)})
      return status()
    } catch (error) {
      failed.add(fallback.digest)
      unavailable()
      throw error
    } finally { promoting=false }
  }
  function buildFailure(commit) {
    write({action:'build-rejected',business:record.business_id,repo:record.repo_id,commit,
      active:active.get(live.stage)?.id})
  }
  return {register,promote,active:stage => active.get(stage),status,healthFailure,restore,
    advisory,approvePatch,buildFailure}
}
