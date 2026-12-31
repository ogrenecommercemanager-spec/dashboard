import {MerchantTransfer} from './MerchantTransfer';
import {Statement} from './Statement';
import {MonthlyBilling} from './MonthlyBilling';
import {BillingSetup} from './BillingSetup';
import {useEffect, useState} from 'react';
import {extendTrial, pricingReview, reviewPricing, type PricingReview} from './catalog.generated';

const labels: Record<string,string> = {
  info: 'Informational site · $10 per month, checkout off',
  promo: '0.05% for 30 days from acceptance, then 0.1% of eligible merchandise',
  cancelled: 'Cancel service and disable checkout',
  monthly: '$10 per month',
  sales: '0.1% of eligible merchandise sales',
  hybrid: '$10 per month plus 0.1% of eligible merchandise sales',
};

export function Pricing({business,token}:{business:string;token:string}) {
  const [statementVersion,refreshStatement]=useState(0);
  const [review,setReview]=useState<PricingReview>();
  const [busy,setBusy]=useState(false);
  const [denied,setDenied]=useState(false);
  const [failed,setFailed]=useState(false);
  const [cardVersion,setCardVersion]=useState(0);
  const [retry,setRetry]=useState(0);
  useEffect(()=>{
    let live=true;
    setFailed(false);
    setDenied(false);
    setReview(undefined);
    pricingReview(token,business).then(data=>{if(live)setReview(data)})
      .catch(error=>{
        if (!live) return;
        if (error?.code === 'FORBIDDEN') setDenied(true);
        else setFailed(true);
      });
    return ()=>{live=false};
  },[business,token,retry]);

  async function send(action:string,plan:string) {
    if(!review || busy)return;
    setBusy(true);
    try {
      setReview(await reviewPricing(token,business,{revision:review.revision,action,plan}));
    } catch {
      setFailed(true);
      setReview(undefined);
    } finally {setBusy(false)}
  }

  async function extend(days:number) {
    if(!review || busy)return;
    setBusy(true);
    try {
      await extendTrial(token,business,{revision:review.trial_revision,days});
      setRetry(n=>n+1);
    } catch {
      setFailed(true);
      setReview(undefined);
    } finally {setBusy(false)}
  }

  if (denied) return <p role="alert">You don’t have access to this plan review.</p>;
  const pending=review?.pending;
  const reply=pending && review.side!==review.proposer;
  const options=['monthly',...(review?.commerce?['sales',...(reply?['hybrid']:[]),...(review.active?['info',...(reply?['promo']:[])]:[])]:[]),...(review?.active?['cancelled']:[])];
  return <><section aria-label="Plan review">
    <h2>Plan review</h2>
    <p>Sandbox only · No real charges. Both parties must agree. Accepted terms take effect immediately in this demo.</p>
    {failed && <p role="alert">Couldn’t confirm these terms. Refresh before taking another action.</p>}
    {review && <>
      {review.payment_issue && <p className="sandbox-note" role="alert">{review.payment_issue}</p>}
      {review.side==='operator' && <p>OEM review · Business {business}</p>}
      <p><strong>Current terms</strong> · {review.permanent_free?'Permanent free access · Both OEM fees waived':review.active==='cancelled'?'Service cancelled':review.active==='promo' && Date.parse(review.promo_end)<=Date.now()?labels.sales:labels[review.active] ?? 'No agreement yet'}</p>
      {review.active==='promo' && <p>Promotional rate ends {new Date(review.promo_end).toUTCString()}</p>}
      {!review.permanent_free && review.active!=='cancelled' && <p>{review.trial_end
        ? <>{review.trial_active?'Trial ends':'Trial ended'} <time dateTime={review.trial_end}>{new Date(review.trial_end).toUTCString()}</time></>
        : '60-day trial begins at first publication.'}</p>}
      {!review.permanent_free && review.side==='owner' && ['monthly','hybrid','info'].includes(review.active) &&
        <BillingSetup token={token} business={business} scheduled={review.scheduled} onSaved={()=>setCardVersion(n=>n+1)}/>}
      {review.side==='owner' && review.active && <MonthlyBilling key={cardVersion} terms={review} business={business} token={token} onScheduled={()=>setRetry(n=>n+1)}/>}
      {review.scheduled && ['monthly','hybrid','info'].includes(review.active) && <p>Coordinate with OEM before accepting a switch away from monthly billing. Stripe must confirm cancellation first.</p>}
      {!review.scheduled && review.active!=='cancelled' && !review.permanent_free && review.side==='operator' && review.trial_active &&
        <form onSubmit={e=>{
          e.preventDefault();
          const days=Number(new FormData(e.currentTarget).get('days'));
          if(window.confirm(`Extend the trial for ${business} by ${days} days?`)) void extend(days);
        }}>
          <label>Additional trial days<input type="number" name="days" min="1" max="365" required/></label>
          <button disabled={busy}>Extend trial</button>
        </form>}
      {!review.permanent_free && review.active!=='cancelled' && <>
      {pending && <p>Proposal #{review.revision} · {labels[pending]} · Waiting for {review.proposer==='owner'?'OEM':'the owner'}</p>}
      {reply && <>
        {(review.commerce || pending==='monthly'||pending==='cancelled') &&
          <button disabled={busy} onClick={()=>send('accept',pending)}>Accept proposal #{review.revision}</button>}
        <button disabled={busy} onClick={()=>send('decline',pending)}>Decline proposal</button>
      </>}
      {(reply || (!pending && review.side==='owner')) && options
        .filter(plan=>plan!==pending && plan!==review.active)
        .map(plan=><button key={plan} disabled={busy}
          onClick={()=>send(reply?'counter':'request',plan)}>{reply?'Counter with':'Request'} {labels[plan]}</button>)}
      </>}
    </>}
    <button disabled={busy || (!failed && !review)} onClick={()=>setRetry(n=>n+1)}>Refresh terms</button>
  </section>
  {review?.can_transfer && <MerchantTransfer business={business} token={token} onSent={()=>refreshStatement(n=>n+1)}/>}
  {review && <Statement key={statementVersion} business={business} token={token}/>}</>;
}
