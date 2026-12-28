import {useState} from 'react';

const usd = new Intl.NumberFormat('en-US', {style:'currency', currency:'USD'});
const money = (cents:number) => usd.format(cents / 100);

// Preview only. A future agreement must use the server's version and eligibility.
function estimate(value:string) {
  if (!/^\d{1,9}(?:\.\d{1,2})?$/.test(value)) return undefined;
  const [whole, fraction=''] = value.split('.');
  const cents = Number(whole) * 100 + Number(fraction.padEnd(2,'0'));
  return Math.round(cents / 1000);
}

export function OfferPreview() {
  const [store, setStore] = useState(false);
  const [sales, setSales] = useState('100');
  const fee = estimate(sales);
  return <section aria-label="OEM pricing preview" className="offer-preview">
    <h2>OEM pricing <small>Preview only</small></h2>
    <p>Your 60-day free trial starts when your site first goes public. Both OEM fees are waived during the trial. Republishing won’t restart it.</p>
    <label>Example site
      <select value={store ? 'store' : 'site'} onChange={e=>setStore(e.target.value==='store')}>
        <option value="site">Site without checkout</option>
        <option value="store">Online store with OEM checkout</option>
      </select>
    </label>
    {store && <>
      <label>Eligible monthly sales in USD
        <input inputMode="decimal" value={sales} onChange={e=>setSales(e.target.value)}
          aria-invalid={fee===undefined} aria-describedby="offer-basis" />
      </label>
      <p id="offer-basis">Use merchandise sales after discounts, excluding shipping and tax.</p>
      {fee===undefined && <p role="alert">Enter 1–9 digits and up to two decimal places.</p>}
    </>}
    <h3>Estimated monthly cost after trial</h3>
    <div aria-live="polite">
      <div className="offer-line"><span>Monthly subscription</span><strong>{money(1000)}</strong></div>
      {store && <div className="offer-line"><span>0.1% of eligible sales</span>
        <strong>{fee===undefined ? '—' : money(fee)}</strong></div>}
    </div>
    {store && <p>Same features with either option. Both cost $10 at $10,000 in eligible monthly sales.
      A combination of both fees can be negotiated separately.</p>}
    <p><strong>Changing plans requires approval.</strong> You can request a review. Your current terms stay in place until you and OEM agree to new terms and the change takes effect.</p>
    <small>Estimates exclude Stripe fees. This example doesn’t change your plan or start billing.</small>
  </section>;
}
