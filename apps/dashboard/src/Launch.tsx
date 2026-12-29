import {useEffect,useState} from 'react';
import type {User} from 'firebase/auth';
import {checkLaunch,manageDomain,stripeOnboardingLink,stripeStatus,type LaunchState} from './catalog.generated';

function SupportSummary({view,units}:{view:LaunchState;units:number}) {
  // Share an allowlisted snapshot. Keep owner contact, domain and provider IDs private.
  const lines = [
    'Step · ' + (view.rehearsal_payment ? 'Rehearsed' : view.launched ? 'Pilot' : 'Launch'),
    'Preview request · ' + (view.preview_request ?? 'None') + ' · ' + (view.preview_attempts ?? 0) + ' attempts',
    'Mock generation units · ' + units,
    !view.stripe ? 'Stripe needs attention. Refresh after reconnecting.' :
      !view.tls ? 'Check domain ownership and TLS.' :
      !view.ready ? 'Review required items above.' : 'Launch checks passed.',
  ];
  const report = ['OEM local onboarding', ...lines].join('\n');
  return <details>
    <summary>Support summary</summary>
    {lines.map(line => <p key={line}>{line}</p>)}
    <a download="onboarding-support.txt" href={'data:text/plain;charset=utf-8,' + encodeURIComponent(report)}>
      Download support summary
    </a>
  </details>;
}

export function Launch({user,business,units}:{user:User;business:string;units:number}){
  const [view,set]=useState<LaunchState>();
  const [busy,working]=useState(false);
  const [message,notice]=useState('');
  const [host,hostname]=useState('');
  async function run(action:string,data?:FormData){
    working(true);notice('');
    try{
      const token=await user.getIdToken();
      if(action==='connect'){
        await stripeOnboardingLink(token,business);
        notice('Simulated redirect requested. Refresh to confirm signed payment status.');
      }
      if(action==='domain'){
        for(const step of ['connect','verify','activate']){
          await manageDomain(token,business,{hostname:host,action:step});
        }
      }
      if(action==='refresh')await stripeStatus(token,business);
      const state=await checkLaunch(token,business,{
        action:['save','launch','checkout','rehearse'].includes(action)?action:'inspect',
        legal:!!data?.has('legal'),tax:!!data?.has('tax'),contact:String(data?.get('contact')??''),shipping:Number(data?.get('shipping')??0)
      });
      set(state);
      if(action==='checkout')notice('Simulation eligible. No payment submitted.');
    }catch{notice('Action blocked. Check your setup and refresh readiness.');}
    finally{working(false);}
  }
  useEffect(()=>{void run('inspect');},[business]);
  return <section><h3>Launch checklist</h3>
    {message && <p role="status">{message}</p>}
    {view && <>
      <form onSubmit={e=>{e.preventDefault();void run('save',new FormData(e.currentTarget));}}>
        <label>Contact email (.test)<input name="contact" type="email" required defaultValue={view.contact}/></label>
        <label>US shipping in cents<input name="shipping" type="number" min="0" required defaultValue={view.shipping}/></label>
        <label><input type="checkbox" name="legal" defaultChecked={view.legal}/> Legal pages reviewed</label>
        <label><input type="checkbox" name="tax" defaultChecked={view.tax}/> Tax settings reviewed</label>
        <button disabled={busy}>Save launch settings</button>
      </form>
      <p>Your business owns the domain and can transfer it. OEM retains the code and manages registration and recurring renewals.
      Proposed coverage includes one domain up to $20 per year. Each premium purchase or renewal requires permission and your acceptance of the exact excess. No purchase here.</p>
      <label>Existing test domain<input value={host} onChange={e=>hostname(e.target.value)}/></label>
      <button disabled={busy||!host} onClick={()=>run('domain')}>Verify test DNS</button>
      <button disabled={busy} onClick={()=>run('connect')}>Connect simulated Stripe</button>
      <ul>{Object.entries({'Legal pages':view.legal,Contact:view.contact,Tax:view.tax,Shipping:view.shipping!==undefined,
        Stripe:view.stripe,Inventory:view.inventory,Domain:view.domain,Preview:view.preview,TLS:view.tls,'Smoke test':view.smoke})
        .map(([name,ok])=><li key={name}>{name} · {ok?'Ready':'Required'}</li>)}</ul>
      <button disabled={busy||!view.ready||view.launched} onClick={()=>run('launch')}>Simulate launch</button>
      {view.launched && <button disabled={busy||!view.ready} onClick={()=>run('checkout')}>Check test checkout</button>}
      {import.meta.env.VITE_PILOT==='1' && view.launched && !view.rehearsal_payment &&
        <button disabled={busy||!view.ready} onClick={()=>run('rehearse')}>Rehearse test purchase</button>}
      {view.rehearsal_payment && <p>Simulated payment recorded. No money moved.</p>}
      <SupportSummary view={view} units={units}/>
    </>}
    <button disabled={busy} onClick={()=>run('refresh')}>Refresh readiness</button>
  </section>;
}
