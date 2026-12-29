import {ReleaseRecovery} from './ReleaseRecovery';
import {DomainSettings} from './DomainSettings';
import {useState} from 'react';
import {provisionStorefront, type StorefrontPreview} from './catalog.generated';

export function StorefrontSetup({token, id}: {token: string; id: string}) {
  const [record, setRecord] = useState<StorefrontPreview>();
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');
  async function provision() {
    setBusy(true);
    setError('');
    try {
      const result = await provisionStorefront(token, id);
      const expected = id === '10000000-0000-4000-8000-000000000001' ? 'cedar' : 'birch';
      if (result.business_id !== id || !/^(cedar|birch)\.localhost:\d+$/.test(result.preview_domain)
        || !result.preview_domain.startsWith(expected + '.'))
        throw Error();
      setRecord(result);
    } catch {
      setRecord(undefined);
      setError('Preview unavailable. Check your access and the local provider.');
    } finally { setBusy(false); }
  }
  const ready = record?.status === 'ready';
  const failed = record?.status === 'failed';
  return <section aria-label="Storefront" style={{padding:'1.4rem', marginBlock:'1.5rem',
    maxWidth:600, font:'15px/1.5 system-ui', background:'#f3f7f4', color:'#193c31',
    border:'1px solid #bdd1c6', borderRadius:14}}>
    <div style={{display:'flex',alignItems:'center',justifyContent:'space-between',flexWrap:'wrap'}}>
      <h3 style={{fontSize:21,margin:0}}>Storefront preview</h3>
      <strong role="status">{busy ? 'Preparing…' : ready ? 'Ready' : failed ? 'Build failed' :
        record ? 'Building' : 'Local only'}</strong>
    </div>
    <p>Starter {record?.starter_version ?? '06.3'} · Private test repository · No public deployment</p>
    {error && <p role="alert">{error}</p>}
    {record && <p style={{overflowWrap:'anywhere'}}>Repository <code>{record.repo_id}</code></p>}
    {failed && <p>Retry to build from the same repository.</p>}
    <button disabled={busy} onClick={provision} style={{background:'#193c31',color:'white',
      padding:'10px 16px',font:'inherit',border:0,borderRadius:8}}>
      {busy ? 'Preparing preview…' : failed ? 'Retry build' : record ? 'Check preview' : 'Create preview'}
    </button>
    {ready && <a href={'https://' + record.preview_domain} style={{marginLeft:16,color:'inherit'}}
      target="_blank" rel="noopener noreferrer">Open preview</a>}
    {ready && <ReleaseRecovery id={id} token={token} />}
    {ready && <DomainSettings id={id} token={token} />}
  </section>;
}
