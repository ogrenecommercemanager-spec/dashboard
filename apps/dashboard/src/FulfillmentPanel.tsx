import { useState } from 'react';
import { getFulfillment, recordFulfillment, type Fulfillment } from './catalog.generated';
import { RequestError, requestRef } from './RequestError';

type Props = { token: string; business: string; onDenied?: (reason: unknown) => void };
const labels: Record<string,string> = {
  pending: 'Paid · Awaiting fulfillment', ready_for_pickup: 'Ready for pickup',
  picked_up: 'Picked up', shipped: 'Shipped', cancelled: 'Cancelled',
  blocked: 'On hold · Check payment and returns',
};

export function FulfillmentPanel({ token, business, onDenied }: Props) {
  const [id,setId] = useState('');
  const [tracking,setTracking] = useState('');
  const [order,setOrder] = useState<Fulfillment>();
  const [error,setError] = useState('');
  const [busy,setBusy] = useState(false);

  async function run(status?: string) {
    if (busy || (status && !order)) return;
    if (status && !window.confirm('Confirm ' + labels[status].toLowerCase() + ' for ' + order?.quantity + ' item(s)?')) return;
    setBusy(true);
    setError('');
    try {
      const next = status && order
        ? await recordFulfillment(token,business,order.order_id,{
          status, quantity:order.quantity, tracking:status==='shipped' ? tracking.trim() : ''
        })
        : await getFulfillment(token,business,id.trim());
      setOrder(next);
      setTracking('');
    } catch (reason) {
      const code=(reason as {code?:string})?.code;
      if (code==='FORBIDDEN' || code==='UNAUTHORIZED') onDenied?.(reason);
      setOrder(undefined);
      setError((status ? 'Update unconfirmed. Reload the order before retrying.'
        : 'Could not load this order. Check the store and order ID.') + requestRef(reason));
    } finally { setBusy(false); }
  }

  return <section aria-label="Order fulfillment">
    <h2>Order fulfillment</h2>
    <form onSubmit={event=>{event.preventDefault();void run();}}>
      <label>Order ID<input required value={id} disabled={busy} onChange={event=>{
        setId(event.target.value); setOrder(undefined); setTracking(''); setError('');
      }}/></label>
      <button disabled={busy || !id.trim()}>Load order</button>
    </form>
    {error && <RequestError text={error}/>}
    {order && <>
      <h3>{order.product} × {order.quantity}</h3>
      <p role="status">{labels[order.status]}</p>
      {order.tracking && <p>Tracking number <strong>{order.tracking}</strong></p>}
      {order.status==='pending' && <fieldset disabled={busy}>
        <legend>Shipping or local pickup</legend>
        <label>Tracking number<input maxLength={100} value={tracking} onChange={e=>setTracking(e.target.value)}/></label>
        <button disabled={!/^[A-Za-z0-9][A-Za-z0-9 ._-]{0,99}$/.test(tracking.trim())}
          onClick={()=>run('shipped')}>Mark shipped</button>
        <button disabled={!!tracking.trim()} onClick={()=>run('ready_for_pickup')}>Mark ready for pickup</button>
      </fieldset>}
      {order.status==='ready_for_pickup' &&
        <button disabled={busy} onClick={()=>run('picked_up')}>Confirm pickup</button>}
    </>}
  </section>;
}
