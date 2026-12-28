import {useEffect,useState} from 'react';
import {monthlyBilling,scheduleMonthly,type MonthlyBilling as Summary,type PricingReview} from './catalog.generated';

const money=(cents:number)=>(cents/100).toLocaleString('en-US',{style:'currency',currency:'USD'});

const notices: Record<string,string> = {
  grace: 'Monthly payment failed. Check your payment method with OEM before the next retry. Public access is still available.',
  checkout_paused: 'New checkout is paused because a monthly payment is overdue. Your site is still visible.',
  extended: 'OEM temporarily extended access. Your invoice is still overdue.',
  suspended: 'Public access is suspended because a monthly payment is overdue.',
  review: 'Public access is suspended. Contact OEM to review payment or ownership before closure.',
  closed: 'OEM closed public access after review. Contact OEM about reopening. Your billing records remain available.',
};

export function MonthlyBilling({token,business,terms,onScheduled}:{
  token:string;business:string;terms:PricingReview;onScheduled:()=>void
}) {
  const [summary,setSummary]=useState<Summary>();
  const [failed,setFailed]=useState(false);
  const [refresh,setRefresh]=useState(0);
  const [busy,setBusy]=useState(false);
  useEffect(()=>{
    let current=true;
    setFailed(false);
    setSummary(undefined);
    monthlyBilling(token,business).then(data=>{if(current)setSummary(data)})
      .catch(()=>{if(current)setFailed(true)});
    return ()=>{current=false};
  },[token,business,terms,refresh]);

  const date=summary?.next_due && new Date(summary.next_due).toUTCString();
  async function enroll(){
    if(!summary || busy || !window.confirm(`Schedule ${money(summary.monthly_cents)} every month on the saved test card starting ${date}?`))return;
    setBusy(true);
    try {
      setSummary(await scheduleMonthly(token,business,{revision:terms.revision,trial_revision:terms.trial_revision}));
      onScheduled();
    } catch {
      setFailed(true);
      setSummary(undefined);
    } finally {setBusy(false)}
  }
  if(!failed && (!summary || (['free','not_required'].includes(summary.state) && !summary.invoices.length)))return null;
  return <section aria-label="Monthly billing">
    <h3>Monthly billing</h3>
    {failed && <p role="alert">Couldn’t confirm the schedule. Refresh billing before retrying.</p>}
    {summary && <>
      {notices[summary.access] && <div role="alert">
        <strong>{notices[summary.access]}</strong>
        {summary.access!=='closed' && <p>Contact OEM to resolve the unpaid invoice. Refresh billing after payment.</p>}
      </div>}
      {summary.state==='scheduled' && summary.access==='active' && <p>Scheduled · {money(summary.monthly_cents)} monthly<br/>Next payment expected {date}</p>}
      {summary.state==='unpublished' && <p>First payment eligible 60 days after publication.</p>}
      {summary.state==='expired' && <p>The trial ended without scheduled billing. Contact OEM for review.</p>}
      {summary.state==='needs_card' && <p>Save a test card to schedule payments.</p>}
      {summary.state==='pending' && <p>Subscription confirmation pending. Retry using the same request.</p>}
      {['ready','pending'].includes(summary.state) && <>
        <p>{money(summary.monthly_cents)} every month starting {date}. No charge today.</p>
        <button disabled={busy} onClick={enroll}>{summary.state==='ready'?'Schedule monthly billing':'Retry confirmation'}</button>
      </>}
      <h4>Paid invoices</h4>
      {summary.invoices.length===0 ? <p>No payments recorded.</p> :
        <ol className="monthly-receipts">{summary.invoices.map(row=><li key={row.reference}>
          <strong>{money(row.cents)}</strong> · Paid {row.paid_on} UTC
          {row.period && <div>Period starting {row.period}</div>}
          <small>{row.reference}</small>
        </li>)}</ol>}
    </>}
    <button disabled={busy} onClick={()=>setRefresh(n=>n+1)}>Refresh billing</button>
  </section>;
}
