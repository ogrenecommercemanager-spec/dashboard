import {useEffect, useState} from 'react';
import {BuyerCheckout} from './BuyerCheckout';
import {startCheckout, type CheckoutResult, stripeOnboardingLink, stripeStatus, type StripeStatus} from './catalog.generated';
import {requestRef} from './RequestError';

const labels: Record<string, string> = {
  disconnected: 'Not connected',
  pending: 'Setup or verification pending',
  restricted: 'Stripe needs more information',
  ready: 'Ready for test payments',
  unknown: 'Verification needed',
};

export function Payments({token, business}: {token: string; business: string}) {
  const [status, setStatus] = useState<StripeStatus>();
  const [error, setError] = useState('');
  const [busy, setBusy] = useState(false);
  const [revision, setRevision] = useState(0);
  useEffect(() => {
    let current = true;
    setStatus(undefined);
    setError('');
    stripeStatus(token, business).then(value => {
      if (current) setStatus(value);
    }).catch(e => {
      if (current) setError('Unable to verify payments.' + requestRef(e));
    });
    return () => { current = false; };
  }, [business, token, revision]);

  async function connect() {
    // Keep the in-memory owner session open during Stripe-hosted onboarding.
    const tab = window.open('about:blank', '_blank');
    if (!tab) return setError('Allow a new tab to continue to Stripe.');
    tab.opener = null;
    setBusy(true);
    setError('');
    try {
      const {url} = await stripeOnboardingLink(token, business);
      if (new URL(url).origin !== 'https://connect.stripe.com') throw Error();
      tab.location.replace(url);
      setRevision(v => v + 1);
    } catch (e) {
      tab.close();
      setError('Could not open Stripe setup.' + requestRef(e));
    } finally {
      setBusy(false);
    }
  }

  useEffect(() => {
    const refresh = () => setRevision(v => v + 1);
    window.addEventListener('focus', refresh);
    const timer = window.setInterval(() => {
      if (!document.hidden) refresh();
    }, 15 * 60 * 1000);
    return () => {
      window.clearInterval(timer);
      window.removeEventListener('focus', refresh);
    };
  }, []);
  return <section aria-label="Payments">
    <h2>Payments <small>Stripe sandbox</small></h2>
    <p>You manage buyer refunds and returns. OEM credits its proportional fee for refunds requested through OEM within 24 hours of verified payment. After that you can still refund buyers, with no fee credit or additional OEM charge.</p>
    <PaidOrder key={business} business={business} token={token}/>
    <strong>{status ? labels[status.status] : error ? 'Status unavailable' : 'Checking…'}</strong>
    <p>{status?.payment_ready ? 'Card payments and payouts are active in the sandbox.' :
      'Test checkout is disabled. Sites without checkout can skip this step.'}</p>
    {status?.payout_warning_at && <p role="status" className="sandbox-note">
      Verify your bank account in Stripe. Payouts may pause on {new Date(status.payout_warning_at).toUTCString()}.
    </p>}
    {status && !status.payment_ready && <p className="sandbox-note">
      <strong>Test data only.</strong> Stripe may ask about the merchant and its owner.
      Use Stripe’s test values. If you see a request for real contact, identity, tax or bank details, close the tab.
    </p>}
    {error && <p role="alert">{error}</p>}
    {status && !status.payment_ready && <button disabled={busy} onClick={connect}>
      {busy ? 'Opening Stripe…' : status.status === 'disconnected' ? 'Connect Stripe' : 'Continue setup'}
    </button>}
    <button disabled={busy} onClick={() => setRevision(v => v + 1)}>Refresh payments</button>
  </section>;
}

function PaidOrder({business,token}:{business:string;token:string}) {
  const [paid,setPaid]=useState<{order:string;result:CheckoutResult}>();
  const [busy,setBusy]=useState(false);
  const [error,setError]=useState('');
  async function lookup(order:string){
    setBusy(true);
    setPaid(undefined);
    setError('');
    try {
      const result=await startCheckout(token,business,{order_id:order,paid_only:true});
      setPaid({order,result});
    } catch(reason) {
      setError('Unable to find a paid order for this store.'+requestRef(reason));
    } finally {setBusy(false)}
  }
  return <details>
    <summary>Manage a paid order or return</summary>
    <form onSubmit={event=>{
      event.preventDefault();
      void lookup(String(new FormData(event.currentTarget).get('order')).trim());
    }}>
      <label>Paid order ID <input name="order" required disabled={busy} onChange={()=>setPaid(undefined)}/></label>
      <button disabled={busy}>Find paid order</button>
    </form>
    {error && <p role="alert">{error}</p>}
    {paid && <BuyerCheckout key={paid.order} order={paid.order} initial={paid.result} token={token} business={business}/>}
  </details>;
}
