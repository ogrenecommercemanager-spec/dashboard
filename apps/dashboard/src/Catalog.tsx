import { StorefrontSetup } from './StorefrontSetup';
import { InventoryEditor } from './InventoryEditor';
import { RequestError, requestRef } from './RequestError';
import { Agents } from './Agents';
import { PriceInput } from './PriceInput';
import { DraftOrderForm } from "./DraftOrderForm";
import { useEffect, useRef, useState, type FormEvent } from 'react';
import { staffPolicyV1, createProduct, listProductsPage, updateProduct, type Product } from './catalog.generated';

const stores = [
  { label: 'Store A', token: 'fixture-a', id: '10000000-0000-4000-8000-000000000001' },
  { label: 'Store B', token: 'fixture-b', id: '10000000-0000-4000-8000-000000000002' },
];
type Store = typeof stores[number] & {role?:string};

export function Catalog({ active, principal, onDenied, localPreviews = false }: {localPreviews?: boolean; onDenied?:(reason:unknown)=>void;active?: Store; principal?: string}) {
  // The workspace keys the catalog by business. A refreshed token for the
  // same store must not discard a draft confirmation or an in-progress edit.
  const [loaded, setStore] = useState<Store>();
  const store = loaded && (active ?? loaded);
  const request = useRef(0);
  useEffect(() => {
    if (active) void load(active);
    return () => { request.current++; };
  }, [active?.id]);
  const permissions = staffPolicyV1[active ? active.role ?? '' : 'owner'] ?? [];
  const [products, setProducts] = useState<Product[]>([]);
  const [cursor, setCursor] = useState<string>();
  const [editing, setEditing] = useState<Product>();
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');
  const [needsReload, setNeedsReload] = useState(false);
  const [notice, setNotice] = useState('');

  async function load(next: Store, after?: string) {
    const attempt = ++request.current;
    setBusy(true);
    setError('');
    setNotice('');
    if (!after) {
      setNeedsReload(false);
      setEditing(undefined);
      setStore(undefined);
      setCursor(undefined);
      setProducts([]);
    }
    try {
      const page = await listProductsPage(next.token, next.id, after);
      if (attempt !== request.current) return;
      setProducts(previous => {
        // A locally created product can also appear on a later server page.
        const byId = new Map(previous.map(p => [p.id, p]));
        for (const p of page.items) byId.set(p.id, p);
        return Array.from(byId.values());
      });
      setCursor(page.nextCursor);
      setStore(next);
    } catch (err) {
      if (attempt !== request.current) return;
      if (onDenied && (err as {code?:string})?.code === 'FORBIDDEN') return onDenied(err);
      const id = (err as {request_id?: string} | null)?.request_id;
      setError('Could not load products.' + (id ? ' Request ID ' + id : ''));
    } finally {
      if (attempt === request.current) setBusy(false);
    }
  }

  function select(product?: Product) {
    setEditing(product);
    setError('');
    setNotice('');
  }

  async function save(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (!store || busy || needsReload) return;
    if (editing && !navigator.onLine) {
      setError('Offline. Changes have not been sent. Reconnect and save again.');
      return;
    }
    const form = event.currentTarget;
    const data = new FormData(form);
    const name = String(data.get('name')).trim();
    const slug = String(data.get('slug'));
    setNotice('');
    setError('');
    if (!name) return setError('Enter a product name.');
    const raw = String(data.get('price') ?? '').trim();
    if (raw && !/^\d+([.]\d{1,2})?$/.test(raw)) return setError('Enter dollars and up to two cents digits.');
    const [whole, fraction = ''] = raw.split('.');
    const cents = raw ? Number(whole + fraction.padEnd(2, '0')) : undefined;
    if (cents !== undefined && cents > 2147483647) return setError('Price exceeds the supported range.');
    const price = cents !== undefined && cents !== editing?.unit_price_minor ? {unit_price_minor:cents} : {};
    const changes = {
      ...price,
      ...(name !== editing?.name && { name }),
      ...(slug !== editing?.slug && { slug }),
    };
    if (!Object.keys(changes).length) return setError('Change the name, slug or price before saving.');
    setBusy(true);
    try {
      const saved = editing
        ? await updateProduct(store.token, store.id, editing.id, {...changes, expected_version: editing.version})
        : await createProduct(store.token, store.id, { name, slug, ...price });
      setProducts(editing ? products.map(p => p.id === saved.id ? saved : p) : [saved, ...products]);
      form.reset();
      select();
      setNotice(editing ? 'Product updated.' : 'Product created.');
    } catch (err) {
      if (onDenied && (err as {code?:string})?.code === 'FORBIDDEN') return onDenied(err);
      const code = (err as {code?:string} | null)?.code;
      if (editing && (!code || code === 'PRODUCT_CONFLICT' || code === 'DB_ERROR')) {
        setNeedsReload(true);
        setError((code === 'PRODUCT_CONFLICT'
          ? 'Another editor changed this product. Reload to see the latest price.'
          : 'Save unconfirmed. Reload to check the saved product before trying again.') + requestRef(err));
        return;
      }
      setError(((err as {code?: string} | null)?.code === 'DUPLICATE_SLUG'
        ? 'That slug is already in use in this store.'
        : 'Could not confirm the save. Reload the store to check.') + requestRef(err));
    } finally {
      setBusy(false);
    }
  }

  return <><section>
    <h2>Products</h2>
    {!active && <><p>Choose a local test owner.</p>
    {stores.map(s => <button key={s.id} disabled={busy} aria-pressed={store === s}
      onClick={() => load(s)}>{s.label}</button>)}</>}
    {active && !busy && !editing && <button onClick={() => load(active)}>
      {loaded ? 'Refresh catalog' : 'Retry catalog'}
    </button>}
    {store && <>
      {!active && localPreviews &&
        <StorefrontSetup key={store.id} id={store.id} token={store.token} />}
      <h3>{store.label} catalog</h3>
      {products.length ? <ul>{products.map(p => <li key={p.id}>
        <button disabled={busy || needsReload} onClick={() => select(p)}>{p.name}</button>
        <small> /{p.slug} · {p.unit_price_minor == null ? 'No price' : p.currency + ' ' + (p.unit_price_minor / 100).toFixed(2)}</small>
      </li>)}</ul> : <p>No products yet.</p>}
      {cursor && !needsReload && <button disabled={busy} onClick={() => load(store, cursor)}>Load more products</button>}
      {needsReload && <button onClick={() => load(store)}>Reload catalog</button>}
      <form key={editing?.id ?? 'new'} onSubmit={save}>
        <fieldset disabled={busy || needsReload} style={{ display: 'grid', gap: 12, padding: 16 }}>
          <legend>{editing ? 'Edit product' : 'New product'}</legend>
          <label>Product name <input name="name" required defaultValue={editing?.name} /></label>
          <label>Slug <input name="slug" required pattern="[a-z0-9]+(-[a-z0-9]+)*"
            title="Use lowercase letters and numbers separated by single hyphens"
            defaultValue={editing?.slug} /></label>
          {permissions.includes('catalog.price') && (!editing?.currency || editing.currency === 'USD') &&
            <PriceInput cents={editing?.unit_price_minor} />}
          <div>
            <button type="submit">{editing ? 'Save changes' : 'Create product'}</button>
            {editing && <button type="button" onClick={() => select()}>Cancel</button>}
          </div>
        </fieldset>
      </form>
      {editing && permissions.includes('inventory.adjust') &&
        <InventoryEditor key={store.id + editing.id} token={store.token} business={store.id} id={editing.id} onDenied={onDenied} />}
      {permissions.includes('orders.draft') && <DraftOrderForm checkout={!!active && permissions.includes('payments.settings')} onDenied={onDenied} key={store.id} principal={principal} token={store.token} business={store.id} products={products.filter(p => p.unit_price_minor != null)} />}
    </>}
    {error && <RequestError text={error}/>}
    {(busy || notice) && <p role="status">{busy ? 'Working…' : notice}</p>}
  </section>
    {active && permissions.includes('agents.manage') &&
      <Agents storeName={active.label} key={active.id} token={active.token} business={active.id} products={products} onDenied={onDenied}/>}
  </>;
}
