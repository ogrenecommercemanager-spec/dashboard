import { useState } from 'react';
import { listProducts, type Product } from './catalog.generated';

const stores = [
  { label: 'Store A', token: 'fixture-a', id: '10000000-0000-4000-8000-000000000001' },
  { label: 'Store B', token: 'fixture-b', id: '10000000-0000-4000-8000-000000000002' },
];

export function Catalog() {
  const [products, setProducts] = useState<Product[]>();
  const [loading, setLoading] = useState(false);
  const [failed, setFailed] = useState(false);

  async function load(store: typeof stores[number]) {
    setLoading(true);
    setProducts(undefined);
    setFailed(false);
    try {
      setProducts(await listProducts(store.token, store.id));
    } catch {
      setFailed(true);
    } finally {
      setLoading(false);
    }
  }

  return <section>
    <h2>Products</h2>
    <p>Choose a local test owner.</p>
    {stores.map(store => <button key={store.id} disabled={loading}
      onClick={() => load(store)}>{store.label}</button>)}
    {loading && <p role="status">Loading products…</p>}
    {failed && <p role="alert">Could not load products.</p>}
    {products && (products.length
      ? <ul>{products.map(p => <li key={p.id}>{p.name}</li>)}</ul>
      : <p>No products yet.</p>)}
  </section>;
}
