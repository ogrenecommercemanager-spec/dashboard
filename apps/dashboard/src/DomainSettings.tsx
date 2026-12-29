import {useState} from 'react';
import {manageDomain, type DomainView} from './catalog.generated';

const usd = (minor: number) => (minor / 100).toLocaleString('en-US', {style:'currency',currency:'USD'});
const button = {padding:'9px 13px',border:'1px solid #9cafa4',borderRadius:7,
  color:'#173d31',background:'white',font:'inherit',cursor:'pointer'};
const row = {display:'flex',gap:8,flexWrap:'wrap' as const,alignItems:'center'};

export function DomainSettings({id,token}:{id:string;token:string}) {
  const [host,hostChanged]=useState('');
  const [view,show]=useState<DomainView>();
  const [busy,setBusy]=useState(false);
  const [error,setError]=useState('');
  const [registrar,choose]=useState('Test North');
  async function run(action:string) {
    setBusy(true);
    setError('');
    const accept = action==='purchase' || action==='renew';
    try {
      const result=await manageDomain(token,id,{hostname:host,action,
        ...(accept && view ? {approval:view.quote_id,accepted_minor:view.contribution_minor}:{}),
        ...(action==='transfer' ? {registrar}:{})});
      show(result);
      hostChanged(result.hostname);
    } catch {
      show(undefined);
      setError('Could not confirm this request. Check access, DNS and approvals or request a fresh quote.');
    } finally {setBusy(false);}
  }
  const action = (key:string,label:string,primary=false) => <button type="button"
    style={primary?{...button,color:'white',background:'#193c31'}:button}
    disabled={busy || !host.trim()} onClick={()=>run(key)}>{label}</button>;
  return <section aria-label="Domain settings" style={{marginTop:18,borderTop:'1px solid #bdd1c6'}}>
    <h3>Domains</h3>
    <p>Your business owns the name. OEM covers up to $20 annually for one domain. This simulation uses .test names and makes no real charges.</p>
    <div style={row}><input aria-label="Domain name" style={{...button,flex:1,minWidth:120,cursor:'text'}}
      disabled={busy} placeholder="cedar.test" value={host} onChange={e=>{hostChanged(e.target.value);show(undefined);setError('')}}/>
      {action('quote','Get quote',true)}{action('connect','Connect existing')}{action('inspect','View status')}</div>
    {error && <p role="alert">{error}</p>}
    {view && <div style={{overflowWrap:'anywhere'}}>
      <p role="status"><strong>{view.hostname}</strong> · {view.status || 'Not connected'}</p>
      {view.quote_id && view.status !== 'reconciliation required' && <div style={{background:'white',borderRadius:10,padding:16}}>
        <strong>{view.operation==='purchase'?'First year':'Renewal'} · {usd(view.price_minor)} including taxes and fees</strong>
        <p>OEM pays {usd(view.price_minor-view.contribution_minor)} · You pay <strong>{usd(view.contribution_minor)}</strong></p>
        <p>Estimated next renewal {usd(view.renewal_minor)} · Your share {usd(Math.max(0,view.renewal_minor-2000))}. Future charges require separate approval.</p>
        {view.premium && <p>Premium name · OEM approval required</p>}
        {action(view.operation,'Approve '+usd(view.contribution_minor)+' for one year',true)}
      </div>}
      {view.status==='reconciliation required' && action('reconcile','Check registrar receipt')}
      {view.challenge && view.manager==='Business' && <p>TXT <code>_oem.{view.hostname}</code> = <code>{view.challenge}</code>
        <br/>{view.hostname.split('.').length===3?'CNAME':'ALIAS'} {view.hostname} → sites.oem.test</p>}
      {view.manager==='OEM' && <p>OEM manages DNS and renewal. Disconnecting keeps registration active.</p>}
      <p>Primary domain · {view.primary_domain || 'Preview only'}<br/>
        Renewal manager · {view.manager}<br/>Next action · {view.action_day ? 'Day '+view.action_day : 'Verify dates'}<br/>
        Registration expires · {view.expiry_day || 'Unconfirmed'} · TLS expires · {view.tls_day || 'Unconfirmed'} (test days)</p>
      <div style={row}>
        {view.challenge && action('verify','Verify DNS and TLS')}
        {view.healthy && action('activate','Make primary',true)}
        {view.healthy && view.primary_domain && view.hostname!==view.primary_domain && action('alias','Add alias')}
        {view.challenge && action('disconnect','Disconnect')}
        {action('sync','Refresh status')}
        {view.manager==='OEM' && !view.transfer && action('renew_quote','Review renewal')}
      </div>
      {view.transfer && <p>Transfer · {view.transfer}</p>}
      {view.manager==='OEM' && !view.transfer && <p style={row}>
        <select aria-label="Destination registrar" value={registrar} onChange={e=>choose(e.target.value)} style={button}>
          <option>Test North</option><option>Test South</option></select>
        {action('transfer','Request transfer')}</p>}
    </div>}
  </section>;
}
