import {BuyerCheckout} from './BuyerCheckout';
import { RequestError, requestRef } from './RequestError';
import { useState, type FormEvent } from 'react';
import { createOrder, type DraftOrder, type NewOrder, type Product } from './catalog.generated';

type Props = { checkout?:boolean; onDenied?:(reason:unknown)=>void; principal?: string; token: string; business: string; products: Product[] };
type Attempt = { key: string; input: NewOrder };

export function DraftOrderForm({ checkout, onDenied, principal, token, business, products }: Props) {
  const storageKey = (principal ? 'owner-order:' + principal + ':' : 'local-order:') + business;
  const [pending, setPending] = useState<Attempt | null>(() =>
    JSON.parse(sessionStorage.getItem(storageKey) ?? 'null'));
  const [order, setOrder] = useState<DraftOrder>();
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');

  async function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (busy) return;
    const data = new FormData(event.currentTarget);
    const attempt = pending ?? {
      key: crypto.randomUUID(),
      input: { items: [{ product_id: String(data.get('product')), quantity: Number(data.get('quantity')) }] },
    };
    // Persist before sending. A lost response must not cause a second draft after reload.
    sessionStorage.setItem(storageKey, JSON.stringify(attempt));
    setPending(attempt);
    setBusy(true);
    setError('');
    try {
      const saved = await createOrder(token, business, attempt.key, attempt.input);
      setOrder(saved);
      sessionStorage.removeItem(storageKey);
      setPending(null);
    } catch (err) {
      const code = (err as {code?: string} | null)?.code;
      if (code === 'FORBIDDEN' && onDenied) return onDenied(err);
      if (code === 'PRODUCT_UNAVAILABLE' || code === 'INVALID_INPUT') {
        setError('Choose a priced product and a positive whole quantity.'+requestRef(err));
        sessionStorage.removeItem(storageKey);
        setPending(null);
      } else {
        setError('Draft unconfirmed. Retry to recover the same order.'+requestRef(err));
      }
    } finally {
      setBusy(false);
    }
  }

  if (order) return <section>
    <h3>Draft saved</h3>
    <p>Order ID: {order.id}</p>
    {order.items.map(line => <p key={line.product_id}>
      {line.quantity} × {line.name} at {line.currency} {(line.unit_price_minor / 100).toFixed(2)} each
    </p>)}
    {checkout && <BuyerCheckout key={order.id} order={order.id} token={token} business={business}/>}
    <button onClick={() => setOrder(undefined)}>New draft</button>
  </section>;

  if (!products.length && !pending) return null;
  return <form onSubmit={submit}>
    <fieldset style={{ display: 'grid', gap: 12, padding: 16, marginTop: 20 }}>
      <legend>Draft order</legend>
      <small>Local test only. No payment or inventory changes.</small>
      <label>Order product <select name="product" disabled={!!pending}
        defaultValue={pending?.input.items[0].product_id} required>
        {products.map(p => <option key={p.id} value={p.id}>{p.name} /{p.slug}</option>)}
      </select></label>
      <label>Quantity <input type="number" name="quantity" min="1" max="2147483647"
        defaultValue={pending?.input.items[0].quantity ?? 1} disabled={!!pending} required /></label>
      <button disabled={busy}>{busy ? 'Saving…' : pending ? 'Retry draft' : 'Create draft order'}</button>
      {error && <RequestError text={error}/>}
    </fieldset>
  </form>;
}
