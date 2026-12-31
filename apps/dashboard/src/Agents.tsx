import { RequestError, requestRef } from './RequestError';
import { useEffect, useRef, useState } from 'react';
import {
  agentState, listAgentReviews, decideAgentReview, type AgentReview,
  grantAgent,
  revokeAgent,
  setAgentMode,
  type AgentState,
  type Product,
  type APIError,
} from './catalog.generated';
import { runDescriptionAgent } from './descriptionAgent';

type Props = { storeName: string; token: string; business: string; products: Product[]; onDenied?: (reason:unknown) => void };
const labels: Record<string, string> = {
  granted: 'Access granted',
  revoked: 'Access revoked',
  enabled: 'Agents resumed',
  paused: 'Agents paused',
  'draft.saved': 'Draft saved for review',
};
const when = (value: string) => new Date(value).toLocaleString();

export function Agents({ token, business, storeName, products, onDenied }: Props) {
  const [reviews, setReviews] = useState<AgentReview[]>([]);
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
    Promise.all([agentState(token, business), listAgentReviews(token, business)])
      .then(([result, rows]) => {
        if (!current) return;
        setState(result);
        setReviews(rows);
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
        e?.code === 'REVIEW_CHANGED' ? 'This preview changed or access expired. Review the latest version.' :
        e?.code === 'FORBIDDEN'
          ? 'This grant is no longer available.'
          : e?.code === 'GRANT_EXHAUSTED'
            ? 'This grant has no drafts left.'
            : 'Check the activity below before retrying.';
      setError(text + (e?.request_id ? ' Request ID ' + e.request_id : ''));
    }
    refresh();
  }
  function decide(row: AgentReview, decision: 'approved' | 'rejected') {
    const { product_id, product_version, revision, policy } = row;
    return change(() => decideAgentReview(token, business, {
      product_id, product_version, revision, policy, decision,
    }));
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
          {reviews.map(row => (
            <article key={row.revision} aria-label="Description review">
              <small>{storeName} · Description agent · Low risk</small>
              <h3>{row.product_name}</h3>
              <small>Previous simulation</small>
              <p style={{whiteSpace:'pre-wrap'}}>{row.previous_copy || 'No description yet'}</p>
              <small>Proposed description</small>
              <blockquote>{row.proposed_copy}</blockquote>
              <small>Revision {row.revision} · {row.policy}</small>
              <p role="status">{({
                awaiting_approval: 'Awaiting approval', simulated: 'Approved · Simulation complete',
                rejected: 'Rejected', blocked: 'Approval unavailable · Check grant and pause status',
                budget_exhausted: 'Preview limit reached for this grant',
              } as Record<string,string>)[row.status]}</p>
              {row.reviewer && <small>Reviewer {row.reviewer} · Request {row.request_id}</small>}
              {!row.request_id && <>
                <p>One simulation per grant. Nothing will go live.</p>
                <button disabled={busy || row.status !== 'awaiting_approval' || row.policy !== 'description-preview-v1'}
                  onClick={() => decide(row,'approved')}>Approve simulation</button>
                <button className="remove" disabled={busy} onClick={() => decide(row,'rejected')}>Reject draft</button>
              </>}
            </article>
          ))}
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
