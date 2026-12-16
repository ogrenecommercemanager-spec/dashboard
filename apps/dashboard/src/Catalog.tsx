import { DraftOrderForm } from "./DraftOrderForm";
import { useEffect, useState, type FormEvent } from 'react';
import { createProduct, listProductsPage, updateProduct, type Product } from './catalog.generated';

const stores = [
  { label: 'Store A', token: 'fixture-a', id: '10000000-0000-4000-8000-000000000001' },
  { label: 'Store B', token: 'fixture-b', id: '10000000-0000-4000-8000-000000000002' },
];
type Store = typeof stores[number];

export function Catalog({ active, principal }: {active?: Store; principal?: string}) {
  useEffect(() => { if (active) void load(active); }, [active]);
  const [store, setStore] = useState<Store>();
  const [products, setProducts] = useState<Product[]>([]);
  const [cursor, setCursor] = useState<string>();
  const [editing, setEditing] = useState<Product>();
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');
  const [notice, setNotice] = useState('');

  async function load(next: Store, after?: string) {
    setBusy(true);
    setError('');
    setNotice('');
    if (!after) {
      setEditing(undefined);
      setStore(undefined);
      setCursor(undefined);
      setProducts([]);
    }
    try {
      const page = await listProductsPage(next.token, next.id, after);
      setProducts(previous => {
        // A locally created product can also appear on a later server page.
        const byId = new Map(previous.map(p => [p.id, p]));
        for (const p of page.items) byId.set(p.id, p);
        return Array.from(byId.values());
      });
      setCursor(page.nextCursor);
      setStore(next);
    } catch (err) {
      const id = (err as {request_id?: string} | null)?.request_id;
      setError('Could not load products.' + (id ? ' Request ID ' + id : ''));
    } finally {
      setBusy(false);
    }
  }

  function select(product?: Product) {
    setEditing(product);
    setError('');
    setNotice('');
  }

  async function save(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (!store || busy) return;
    const form = event.currentTarget;
    const data = new FormData(form);
    const name = String(data.get('name')).trim();
    const slug = String(data.get('slug'));
    setNotice('');
    setError('');
    if (!name) return setError('Enter a product name.');
    const changes = {
      ...(name !== editing?.name && { name }),
      ...(slug !== editing?.slug && { slug }),
    };
    if (!Object.keys(changes).length) return setError('Change the name or slug before saving.');
    setBusy(true);
    try {
      const saved = editing
        ? await updateProduct(store.token, store.id, editing.id, changes)
        : await createProduct(store.token, store.id, { name, slug });
      setProducts(editing ? products.map(p => p.id === saved.id ? saved : p) : [saved, ...products]);
      form.reset();
      select();
      setNotice(editing ? 'Product updated.' : 'Product created.');
    } catch (err) {
      setError((err as {code?: string} | null)?.code === 'DUPLICATE_SLUG'
        ? 'That slug is already in use in this store.'
        : 'Could not confirm the save. Reload the store to check.');
    } finally {
      setBusy(false);
    }
  }

  return <section>
    <h2>Products</h2>
    {!active && <><p>Choose a local test owner.</p>
    {stores.map(s => <button key={s.id} disabled={busy} aria-pressed={store === s}
      onClick={() => load(s)}>{s.label}</button>)}</>}
    {store && <>
      <h3>{store.label} catalog</h3>
      {products.length ? <ul>{products.map(p => <li key={p.id}>
        <button disabled={busy} onClick={() => select(p)}>{p.name}</button>
        <small> /{p.slug}</small>
      </li>)}</ul> : <p>No products yet.</p>}
      {cursor && <button disabled={busy} onClick={() => load(store, cursor)}>Load more products</button>}
      <form key={editing?.id ?? 'new'} onSubmit={save}>
        <fieldset disabled={busy} style={{ display: 'grid', gap: 12, padding: 16 }}>
          <legend>{editing ? 'Edit product' : 'New product'}</legend>
          <label>Product name <input name="name" required defaultValue={editing?.name} /></label>
          <label>Slug <input name="slug" required pattern="[a-z0-9]+(-[a-z0-9]+)*"
            title="Use lowercase letters and numbers separated by single hyphens"
            defaultValue={editing?.slug} /></label>
          <div>
            <button type="submit">{editing ? 'Save changes' : 'Create product'}</button>
            {editing && <button type="button" onClick={() => select()}>Cancel</button>}
          </div>
        </fieldset>
      </form>
      <DraftOrderForm key={store.id} principal={principal} token={store.token} business={store.id} products={products} />
    </>}
    {error && <p role="alert">{error}</p>}
    {(busy || notice) && <p role="status">{busy ? 'Working…' : notice}</p>}
  </section>;
}
