import { useState, type FormEvent } from 'react';
import { getInventory, adjustInventory, type Inventory } from './catalog.generated';
import { RequestError, requestRef } from './RequestError';

type Props = { token: string; business: string; id: string; onDenied?: (reason: unknown) => void };

export function InventoryEditor({ token, business, id, onDenied }: Props) {
  const [snapshot, setSnapshot] = useState<Inventory>();
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');
  const [quantity, setQuantity] = useState('');
  const target = Number(quantity);

  async function run(edit?: FormEvent) {
    edit?.preventDefault();
    if (busy || (edit && !snapshot)) return;
    setBusy(true);
    setError('');
    try {
      const next = edit && snapshot
        ? await adjustInventory(token, business, id, { ...snapshot, delta: target - snapshot.available })
        : await getInventory(token, business, id);
      setSnapshot(next);
      setQuantity('');
    } catch (reason) {
      const code = (reason as {code?: string})?.code;
      setSnapshot(undefined);
      setQuantity('');
      if (code === 'FORBIDDEN' || code === 'UNAUTHORIZED') onDenied?.(reason);
      const message = code === 'INVENTORY_CONFLICT' ? 'Stock changed. Reload and review before saving.'
        : code === 'NOT_FOUND' ? 'Inventory is not configured for this product.'
        : edit ? 'Could not confirm the change. Reload inventory before trying again.'
        : 'Could not load inventory.';
      setError(message + requestRef(reason));
    } finally {
      setBusy(false);
    }
  }

  return <form onSubmit={run}>
    <fieldset disabled={busy} style={{ display: 'grid', gap: 12, padding: 16 }}>
      <legend>Inventory</legend>
      {snapshot && <>
        <strong>Available to sell: {snapshot.available}</strong>
        <label>New available quantity <input type="number" min="0" max="2147483647"
          step="1" required value={quantity} onChange={e => setQuantity(e.target.value)} /></label>
        <small>Reserved and sold units stay allocated.</small>
        <div><button disabled={!quantity || target === snapshot.available}>Save inventory</button></div>
      </>}
      <div><button type="button" onClick={() => run()}>{snapshot || error ? 'Reload inventory' : 'Load inventory'}</button></div>
      {error && <RequestError text={error} />}
    </fieldset>
  </form>;
}
