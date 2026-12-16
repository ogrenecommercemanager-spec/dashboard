import { RequestError, requestRef } from './RequestError';
import { useEffect, useRef, useState } from 'react';
import {
  agentState,
  grantAgent,
  revokeAgent,
  setAgentMode,
  type AgentState,
  type Product,
  type APIError,
} from './catalog.generated';
import { runDescriptionAgent } from './descriptionAgent';

type Props = { token: string; business: string; products: Product[]; onDenied?: (reason:unknown) => void };
const labels: Record<string, string> = {
  granted: 'Access granted',
  revoked: 'Access revoked',
  enabled: 'Agents resumed',
  paused: 'Agents paused',
  'draft.saved': 'Draft saved for review',
};
const when = (value: string) => new Date(value).toLocaleString();

export function Agents({ token, business, products, onDenied }: Props) {
  const [state, setState] = useState<AgentState>();
  const [choice, setChoice] = useState('');
  const [error, setError] = useState('');
  const [busy, setBusy] = useState(false);
  const [revision, setRevision] = useState(0);
  const [now, setNow] = useState(Date.now());
  // Tab memory only. An old grant stays revocable after losing its secret.
  const keys = useRef(new Map<string, string>());
  const paused = state?.mode === 'paused';
  const selected = products.find((p) => p.id === choice) ?? products[0];
  const title = (id: string) => products.find((p) => p.id === id)?.name ?? 'Product ' + id.slice(0, 8);
  useEffect(() => {
    let current = true;
    agentState(token, business)
      .then((result) => {
        if (!current) return;
        setState(result);
        setNow(Date.now());
        for (const grant of result.grants) if (grant.status !== 'active') keys.current.delete(grant.id);
      })
      .catch((e: APIError) => {
        if (!current) return;
        if (e?.code === 'FORBIDDEN') return onDenied?.(e);
        setState(undefined);
        setError('Could not load agent access. Refresh to retry.'+requestRef(e));
      })
      .finally(() => {
        if (current) setBusy(false);
      });
    return () => {
      current = false;
    };
  }, [token, business, revision]);
  useEffect(() => {
    const timer = setInterval(() => setNow(Date.now()), 1000);
    return () => clearInterval(timer);
  }, []);
  function refresh() {
    setBusy(true);
    setRevision((n) => n + 1);
  }
  async function change(action: () => Promise<unknown>, agent = false) {
    if (busy) return;
    setBusy(true);
    setError('');
    try {
      await action();
    } catch (reason) {
      const e = reason as APIError;
      if (!agent && e?.code === 'FORBIDDEN') return onDenied?.(e);
      const text =
        e?.code === 'FORBIDDEN'
          ? 'This grant is no longer available.'
          : e?.code === 'GRANT_EXHAUSTED'
            ? 'This grant has no drafts left.'
            : 'Check the activity below before retrying.';
      setError(text + (e?.request_id ? ' Request ID ' + e.request_id : ''));
    }
    refresh();
  }
  return (
    <section className="agents">
      <h2>Agent access</h2>
      <p>
        Let a local test agent draft descriptions for one product. Each grant lasts 15 minutes and allows
        three drafts. Nothing is published or billed.
      </p>
      <button
        disabled={busy}
        onClick={() => {
          setError('');
          refresh();
        }}
      >
        Refresh activity
      </button>
      {error && <RequestError text={error}/>}
      {state && (
        <>
          <button
            disabled={busy}
            onClick={() =>
              change(() => setAgentMode(token, business, { mode: paused ? 'enabled' : 'paused' }))
            }
          >
            {paused ? 'Resume agents' : 'Pause agents'}
          </button>
          {paused && (
            <p role="status">
              All agent runs and new grants are paused for this business. Expiry times still apply.
            </p>
          )}
          {selected ? (
            <div className="agent-setup">
              <label>
                Product for description
                <select disabled={busy} value={selected.id} onChange={(e) => setChoice(e.target.value)}>
                  {products.map((p) => (
                    <option key={p.id} value={p.id}>
                      {p.name} /{p.slug}
                    </option>
                  ))}
                </select>
              </label>
              <button
                disabled={paused || busy}
                onClick={() =>
                  change(async () => {
                    const issued = await grantAgent(token, business, { product_id: selected.id });
                    keys.current.set(issued.id, issued.token);
                  })
                }
              >
                Allow description drafts
              </button>
              <small>Run the agent in this tab. Reloading or switching businesses clears its key.</small>
            </div>
          ) : (
            <p>Create a product to try a description draft.</p>
          )}
          {state.grants.map((g, index) => {
            const expired = Date.parse(g.expires_at) <= now;
            if (g.status !== 'active' || expired) {
              if (index !== 0 || g.status === 'revoked') return null;
              return (
                <p key={g.id} role="status">
                  {title(g.product_id)} ·{' '}
                  {g.status === 'exhausted' ? 'All three drafts saved.' : 'Access expired.'}
                </p>
              );
            }
            const key = keys.current.get(g.id);
            const product = products.find((p) => p.id === g.product_id);
            return (
              <article key={g.id}>
                <strong>{title(g.product_id)}</strong>
                <small>
                  Description drafts only · {g.remaining} {g.remaining === 1 ? 'draft' : 'drafts'} left ·
                  Expires {when(g.expires_at)}
                </small>
                {key && product ? (
                  <button
                    disabled={paused || busy}
                    onClick={() =>
                      change(
                        () =>
                          runDescriptionAgent(key, business, g.product_id, product.name, g.remaining),
                        true,
                      )
                    }
                  >
                    Run test agent
                  </button>
                ) : (
                  <small>
                    {key ? 'Load this product in the catalog to run.' : 'Key unavailable in this tab.'}
                  </small>
                )}
                <button
                  disabled={busy}
                  className="remove"
                  onClick={() => change(() => revokeAgent(token, business, g.id))}
                >
                  Revoke access
                </button>
              </article>
            );
          })}
          {state.activity.length > 0 && (
            <>
              <h3>Recent activity</h3>
              {state.activity.map((event) => (
                <article key={event.id}>
                  <strong>{labels[event.action]}</strong>
                  <small>
                    {event.product_id && title(event.product_id) + ' · '}
                    {when(event.created_at)}
                  </small>
                  {event.description && <blockquote>{event.description}</blockquote>}
                  <details>
                    <summary>Request details</summary>
                    <small>
                      {event.grant_id && 'Grant ' + event.grant_id + ' · '}Request {event.request_id}
                    </small>
                  </details>
                </article>
              ))}
            </>
          )}
        </>
      )}
    </section>
  );
}
