import {useState} from 'react';
import {getRecovery, restoreStorefront, type RecoveryView} from './catalog.generated';

export function ReleaseRecovery({id,token}:{id:string;token:string}) {
  const [view,show]=useState<RecoveryView>();
  const [busy,working]=useState(false);
  const [notice,tell]=useState('');
  async function check(restore?:RecoveryView) {
    working(true);
    tell('');
    try {
      const result=restore
        ? await restoreStorefront(token,id,{current_id:restore.current_id,restore_id:restore.restore_id})
        : await getRecovery(token,id);
      if (result.business_id!==id || (restore && result.current_id!==restore.restore_id)) throw Error();
      show(result);
      if (restore) tell('Restored and verified the previous release.');
    } catch {
      show(undefined);
      tell('Could not confirm release status. Check access and refresh before another action.');
    } finally {working(false);}
  }
  const unavailable=view?.status==='maintenance';
  const failed=view?.status==='unhealthy';
  const button={padding:'10px 15px',borderRadius:8,border:0,color:'white',background:'#193c31',font:'inherit'};
  return <section aria-label="Release recovery" style={{marginTop:18,borderTop:'1px solid #bdd1c6'}}>
    <h3>Release recovery</h3>
    <p>Simulated production · Restores only this store’s files and API binding.</p>
    {view && <div style={{background:'white',padding:16,borderRadius:10,marginBottom:16}}>
      <strong style={{color:failed||unavailable?'#8c321b':'#193c31'}}>
        {unavailable?'Maintenance':failed?'Health check failed':'Healthy'}
      </strong>
      <p>Starter {view.starter_version} · Release <code>{view.current_id.slice(0,8)}</code></p>
      {failed && view.restore_id && <>
        <p>Last healthy release <code>{view.restore_id.slice(0,8)}</code></p>
        <button disabled={busy} onClick={()=>check(view)} style={button}>Restore last healthy release</button>
      </>}
      {unavailable && <p>No safe fallback is available. A reviewed release is required.</p>}
    </div>}
    <button disabled={busy} onClick={()=>check()} style={{...button,background:'white',color:'#193c31',border:'1px solid #9cafa4'}}>
      {busy?'Checking…':'Check release health'}
    </button>
    <p role="status">{notice}</p>
  </section>;
}
