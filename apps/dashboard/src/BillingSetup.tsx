import {useEffect,useState} from 'react';
import {billingStatus,startBillingSetup,type BillingSetup as Setup} from './catalog.generated';

export function BillingSetup({business,token,onSaved,scheduled}:{business:string;token:string;onSaved:()=>void;scheduled:boolean}) {
  const [setup,setSetup]=useState<Setup>();
  const [busy,setBusy]=useState(false);
  const [failed,setFailed]=useState(false);
  useEffect(()=>{
    let current=true;
    billingStatus(token,business).then(value=>{if(current)setSetup(value)})
      .catch(()=>{if(current)setFailed(true)});
    return ()=>{current=false};
  },[business,token]);

  async function check() {
    setBusy(true);
    setFailed(false);
    try {
      const data=await startBillingSetup(token,business);
      setSetup(data);
      if(data.state==='saved')onSaved();
    }
    catch {setFailed(true)}
    finally {setBusy(false)}
  }
  if(setup?.state==='not_required')return null;
  const saved=setup?.state==='saved';
  return <section aria-label="OEM billing">
    <h3>OEM billing</h3>
    {saved ? <p>Test payment method saved.{!scheduled && " No subscription started."}</p> : <>
      <p>Save a test card with Stripe for monthly OEM fees. No charge today.</p>
      {failed && <p role="alert">Couldn’t confirm setup. Try again or refresh terms.</p>}
      {setup?.state==='open' && setup.url.startsWith('https://checkout.stripe.com/') &&
        <p><a href={setup.url} target="_blank" rel="noreferrer">Open Stripe Checkout</a> in a new tab, then return here to verify.</p>}
      <button disabled={busy || (!setup && !failed)} onClick={check}>
        {setup?.state==='pending'||setup?.state==='open'?'Verify saved card':'Set up test card'}
      </button>
    </>}
  </section>;
}
