import {useEffect,useState} from 'react';
import {refundOrder,startCheckout, type CheckoutResult} from './catalog.generated';
import {RequestError,requestRef} from './RequestError';

const usd=(cents:number)=> (cents/100).toLocaleString('en-US',{style:'currency',currency:'USD'});

export function BuyerCheckout({business,token,order,initial}:{business:string;token:string;order:string;initial?:CheckoutResult}) {
  const [quote,setQuote]=useState<CheckoutResult | undefined>(initial);
  const [busy,setBusy]=useState(false);
  const [error,setError]=useState('');
  const [amount,setAmount]=useState('');
  const [units,setUnits]=useState(0);
  const [now,setNow]=useState(Date.now);
  const deadline=Number(quote?.credit_until);
  const minutes=Math.max(0,Math.ceil((deadline-now)/60000));
  useEffect(()=>{
    if(!quote?.paid)return;
    setNow(Date.now());
    const timer=setInterval(()=>setNow(Date.now()),1000);
    return ()=>clearInterval(timer);
  },[quote]);
  async function inventory(change:{shipped?:boolean;sellable_total?:number},message:string){
    if(busy || !window.confirm(message))return;
    setBusy(true);
    setError('');
    try{
      setQuote(await startCheckout(token,business,{order_id:order,...change}));
      setUnits(0);
    }catch(reason){
      setError('Inventory update unconfirmed. Refresh the order before retrying.'+requestRef(reason));
    }finally{setBusy(false)}
  }
  async function refund(cents:number){
    if(!quote || busy || !Number.isSafeInteger(cents) || cents<=0 || cents>quote.total-quote.refunded)return;
    const expect_credit=quote.fee>0 && Date.now()<deadline;
    const credit=quote.fee===0?'No OEM fee was charged.':expect_credit?'OEM credits the proportional fee.':'OEM retains its fee. No additional OEM charge.';
    if(!quote.shipped && cents<quote.total-quote.refunded && (!Number.isInteger(units)||units<0||units>quote.quantity-quote.restocked)){
      setError('Enter a whole number of remaining unshipped units.');return;
    }
    const count=quote.shipped?0:cents===quote.total-quote.refunded?quote.quantity-quote.restocked:units;
    if(!window.confirm('Refund '+usd(cents)+' to the buyer? '+credit+' Restock '+count+' unit(s).'))return;
    setBusy(true);
    setError('');
    try{
      setQuote(await refundOrder(token,business,{order_id:order,prior:quote.refunded,amount:cents,units:cents===quote.total-quote.refunded?0:count,expect_credit}));
      setAmount(''); setUnits(0);
    }catch(reason){
      setError('Refund unconfirmed. Refresh and retry the same amount and quantity. Existing requests keep their original fee terms.'+requestRef(reason));
    }finally{setBusy(false)}
  }
  async function prepare() {
    setBusy(true);
    setError('');
    try {
      setQuote(await startCheckout(token,business,{order_id:order}));
    } catch (reason) {
      setQuote(undefined);
      setError('Checkout unavailable. Check stock, current pricing, publication and payment readiness.'+requestRef(reason));
    } finally {setBusy(false)}
  }
  return <section aria-label="Test checkout">
    <h3>Test checkout</h3>
    {!quote && <p>Preparing checkout holds stock and this price for 15 minutes. Use a configured sandbox item.</p>}
    {error && <RequestError text={error}/>}
    {quote && <>
      <p>Merchandise {usd(quote.merchandise+quote.discount)} · Discount −{usd(quote.discount)}</p>
      <p>Shipping {usd(quote.shipping)} · Test tax {usd(quote.tax)}</p>
      <p><strong>Buyer total {usd(quote.total)}</strong></p>
      <p>OEM fee {usd(quote.fee)} on {usd(quote.merchandise)} of merchandise. The merchant pays this fee.</p>
      {quote.paid && <fieldset disabled={busy}>
        <legend>Shipment and inventory</legend>
        <p>{quote.restocked} of {quote.quantity} units restocked</p>
        {!quote.shipping_known && <button onClick={()=>inventory({shipped:false},'Confirm this order has not shipped? Fully refunded units will return to stock.')}>Confirm unshipped</button>}
        {!quote.shipped && (!quote.shipping_known || (quote.refunded<quote.total && quote.restocked<quote.quantity)) &&
          <button onClick={()=>inventory({shipped:true},'Confirm the remaining items have shipped? This cannot be undone.')}>Mark shipped</button>}
        {quote.shipped && <p>Shipped. Only restock items received back in sellable condition.</p>}
        {quote.shipped && quote.refunded>0 && quote.restocked<quote.quantity &&
          <form onSubmit={event=>{event.preventDefault(); const n=Number(new FormData(event.currentTarget).get('sellable'));
            void inventory({sellable_total:n},'Confirm '+(n-quote.restocked)+' additional sellable units received?')}}>
            <label>Total sellable units returned including previous restocks <input name="sellable" required type="number" min={quote.restocked+1} max={quote.quantity}/></label>
            <button>Confirm sellable return</button>
          </form>}
        {!quote.shipped && quote.shipping_known && quote.restocked===quote.quantity && <p>Fulfillment canceled</p>}
      </fieldset>}
      {quote.paid && quote.shipping_known && quote.refunded<quote.total && <fieldset disabled={busy}>
        <legend>Refund buyer</legend>
        <p>You handle customer communication and returns. No extra OEM refund charge.</p>
        {quote.fee>0 && <p>{minutes>0 ? 'Proportional OEM fee credit available for '+Math.floor(minutes/60)+'h '+minutes%60+'m. Ends '+new Date(deadline).toLocaleString()+'.' : '24 hours have passed. OEM keeps its fee on new refunds.'}</p>}
        {!quote.shipped && <p>Full refunds automatically restock remaining units. For a partial price adjustment leave the quantity at zero.</p>}
        {!quote.shipped && <label>Unshipped units to restock for a partial refund <input type="number" min={0} max={quote.quantity-quote.restocked} value={units} onChange={e=>setUnits(Number(e.target.value))}/></label>}
        <form onSubmit={event=>{event.preventDefault(); void refund(Math.round(Number(amount)*100))}}>
          <label>Refund amount (USD) <input type="number" min="0.01" max={(quote.total-quote.refunded)/100} step="0.01" required
            value={amount} onChange={event=>setAmount(event.target.value)}/></label>
          <button>Refund amount</button>
          <button type="button" onClick={()=>refund(quote.total-quote.refunded)}>Refund remaining balance</button>
        </form>
      </fieldset>}
      {quote.paid ? <p role="status">{quote.refunded===0 ? 'Paid · Payment verified' :
        quote.refunded===quote.total ? 'Fully refunded' :
          `Partially refunded · ${usd(quote.refunded)} returned · ${usd(quote.total-quote.refunded)} remaining`}</p> : <>
        {quote.url.startsWith('https://checkout.stripe.com/') &&
          <a href={quote.url} target="_blank" rel="noreferrer">Open Stripe Checkout</a>}
        <p>Awaiting verified payment. Return here after checkout to refresh.</p>
      </>}
    </>}
    <button disabled={busy} onClick={prepare}>{quote?'Refresh payment':'Prepare checkout'}</button>
  </section>;
}
