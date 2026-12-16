import { RequestError } from './RequestError';
import { useEffect, useState } from 'react';
import { getAuth, signOut } from 'firebase/auth';
import {
  appointOwner,
  closeAccount,
  listOwners,
  type APIError,
  type OwnerCandidate,
} from './catalog.generated';

function reference(e: APIError) {
  return e?.request_id ? ' Request ID ' + e.request_id : '';
}

export function Ownership({
  token,
  business,
  refresh,
  onChange,
  onDenied,
}: {
  token: string;
  business: string;
  refresh: number;
  onChange: (message: string) => void;
  onDenied: (reason:unknown) => void;
}) {
  const [rows, setRows] = useState<OwnerCandidate[]>();
  const [choice, setChoice] = useState<{ person: OwnerCandidate; action: 'add' | 'transfer' }>();
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');
  const primary = rows?.some((m) => m.relation === 'self' && m.designation === 'primary');
  useEffect(() => {
    let current = true;
    setChoice(undefined);
    setRows(undefined);
    setError('');
    listOwners(token, business)
      .then((data) => {
        if (current) setRows(data);
      })
      .catch((e: APIError) => {
        if (!current) return;
        if (e?.code === 'FORBIDDEN') return onDenied(e);
        setError('Could not load ownership. Refresh the team.' + reference(e));
      });
    return () => {
      current = false;
    };
  }, [token, business, refresh]);
  async function confirm() {
    if (busy || !choice) return;
    setBusy(true);
    setError('');
    try {
      await appointOwner(token, business, { membership_id: choice.person.id, action: choice.action });
      onChange(
        choice.action === 'add' ? 'Co-owner added.' : 'Ownership transferred. You remain a co-owner.',
      );
    } catch (reason) {
      const e = reason as APIError;
      if (e?.code === 'FORBIDDEN') return onDenied(e);
      setError('Refresh the team to check ownership before retrying.' + reference(e));
    } finally {
      setBusy(false);
      setChoice(undefined);
    }
  }
  return (
    <div>
      <h3>Business ownership</h3>
      {error && <RequestError text={error}/>}
      {rows && (
        <>
          <p>
            {primary
              ? 'You are the primary owner. Choose an Admin to share ownership or hand over the business.'
              : 'Only the primary owner can change ownership.'}
          </p>
          {rows.map((m) => (
            <div className="invite-row" key={m.id}>
              <div>
                <strong>{m.relation === 'self' ? 'You' : m.label}</strong>
                <div>
                  {m.designation === 'primary'
                    ? 'Primary owner'
                    : m.role === 'owner'
                      ? 'Co-owner'
                      : 'Admin'}
                </div>
              </div>
              {primary && m.relation === 'other' && (
                <div>
                  {m.role === 'admin' && (
                    <button disabled={busy} onClick={() => setChoice({ person: m, action: 'add' })}>
                      Add co-owner
                    </button>
                  )}
                  <button disabled={busy} onClick={() => setChoice({ person: m, action: 'transfer' })}>
                    Transfer ownership
                  </button>
                </div>
              )}
            </div>
          ))}
          {choice && (
            <div className="invite-result">
              <strong>
                {choice.action === 'add'
                  ? 'Give full owner access to '
                  : 'Transfer primary ownership to '}
                {choice.person.label}?
              </strong>
              <p>
                {choice.action === 'add'
                  ? 'They can manage prices, staff and agents. You stay primary.'
                  : 'You will stay a co-owner. Only the new primary owner can transfer ownership again.'}
              </p>
              <button disabled={busy} onClick={confirm}>
                {choice.action === 'add' ? 'Confirm co-owner' : 'Confirm transfer'}
              </button>
              <button disabled={busy} onClick={() => setChoice(undefined)}>
                Cancel
              </button>
            </div>
          )}
        </>
      )}
    </div>
  );
}

export function AccountClosure({
  token,
  id,
  email,
}: {
  token: string;
  id: string;
  email: string | null;
}) {
  const [open, setOpen] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');
  async function close() {
    if (busy) return;
    setBusy(true);
    setError('');
    try {
      await closeAccount(token);
      for (const k of Object.keys(sessionStorage)) {
        if (k.startsWith('owner-order:' + id + ':') || k.startsWith('owner-create:' + id + ':'))
          sessionStorage.removeItem(k);
      }
      await signOut(getAuth());
    } catch (reason) {
      const e = reason as APIError;
      setError(
        (e?.code === 'TRANSFER_REQUIRED'
          ? 'Transfer primary ownership in every business before closing your account. No access was removed.'
          : 'Could not confirm closure. Refresh your access before retrying.') + reference(e),
      );
    } finally {
      setBusy(false);
    }
  }
  return (
    <section>
      <h2>Account</h2>
      {!open ? (
        <button className="remove" onClick={() => setOpen(true)}>
          Close account
        </button>
      ) : (
        <>
          <strong>Close platform access for {email}?</strong>
          <p>
            This permanently ends your access to all businesses and cancels your pending staff
            invitations. Order history and audit records stay with each business. Your local Firebase
            login remains.
          </p>
          {error && <RequestError text={error}/>}
          <button className="remove" disabled={busy} onClick={close}>
            Confirm account closure
          </button>
          <button
            disabled={busy}
            onClick={() => {
              setOpen(false);
              setError('');
            }}
          >
            Cancel
          </button>
        </>
      )}
    </section>
  );
}
