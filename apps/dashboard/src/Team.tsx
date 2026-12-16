import { useState, useEffect, type FormEvent } from 'react';
import { getAuth, applyActionCode, sendEmailVerification, type User } from 'firebase/auth';
import {
  acceptInvitation,
  inviteStaff,
  listInvitations,
  staffPolicyV1,
  type Invitation,
} from './catalog.generated';

function message(err: unknown, text: string) {
  const id = (err as { request_id?: string })?.request_id;
  return id ? text + ' Request ID ' + id : text;
}

export function Team({ token, business, role, ownEmail }: { ownEmail: string | null; token: string; business: string; role: string }) {
  const [rows, setRows] = useState<Invitation[]>([]);
  const [error, setError] = useState('');
  const [copied, setCopied] = useState(false);
  const [code, setCode] = useState('');
  const [busy, setBusy] = useState(false);
  const [refresh, setRefresh] = useState(0);
  useEffect(() => {
    let current = true;
    listInvitations(token, business)
      .then((data) => {
        if (current) setRows(data);
      })
      .catch((e) => {
        if (current) setError(message(e, 'Could not load invitations.'));
      });
    return () => {
      current = false;
    };
  }, [business, token, refresh]);
  async function invite(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (busy) return;
    const form = event.currentTarget;
    const fields = new FormData(form);
    const email = String(fields.get('email')).trim();
    if (email.toLowerCase() === ownEmail?.trim().toLowerCase()) {
      setError('You cannot invite yourself.');
      return;
    }
    setBusy(true);
    setError('');
    setCode('');
    setCopied(false);
    try {
      const invite = await inviteStaff(token, business, {
        email,
        role: String(fields.get('role')),
      });
      setCode(invite.code);
      setRefresh((v) => v + 1);
      form.reset();
    } catch (e) {
      setError(message(e, 'Could not issue this invitation. Check the email and your permissions.'));
    } finally {
      setBusy(false);
    }
  }
  return (
    <section>
      <h2>Team</h2>
      <form onSubmit={invite}>
        <label>
          Staff email
          <input name="email" type="email" required maxLength={254} />
        </label>
        <label>
          Staff role
          <select name="role">
            <option value="employee">Employee · Edit catalog content</option>
            {staffPolicyV1[role]?.includes('staff.invite.admin') && (
              <option value="admin">Admin · Also draft orders and invite employees</option>
            )}
          </select>
        </label>
        <button disabled={busy}>Create invitation</button>
      </form>
      {code && (
        <div className="invite-result">
          <label>
            Share this code
            <input readOnly value={code} onFocus={(e) => e.target.select()} />
          </label>
          <small>
            Give it privately to the invited account. It works once for 24 hours. No email is sent.
          </small>
          <button
            onClick={async () => {
              try {
                await navigator.clipboard.writeText(code);
                setCopied(true);
              } catch {
                setError('Select the code and copy it manually.');
              }
            }}
          >
            {copied ? 'Copied' : 'Copy code'}
          </button>
          <button onClick={() => setCode('')}>Hide code</button>
        </div>
      )}
      {error && <p role="alert">{error}</p>}
      <h3>Invitation history</h3>
      <button
        disabled={busy}
        onClick={() => {
          setError('');
          setRefresh((v) => v + 1);
        }}
      >
        Refresh invitations
      </button>
      {rows.map((r) => (
        <div key={r.id} className="invite-row">
          <span>{r.email}</span>
          <small>
            {r.role} · {r.status}
          </small>
        </div>
      ))}
    </section>
  );
}

export function Join({ user, onJoined }: { user: User; onJoined: (id: string) => void }) {
  const [verified, setVerified] = useState(user.emailVerified);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');
  async function verify() {
    setBusy(true);
    setError('');
    try {
      await sendEmailVerification(user);
      const response = await fetch('/__test/inbox', {
        method: 'POST',
        headers: { Authorization: 'Bearer ' + (await user.getIdToken()) },
      });
      if (!response.ok) throw Error();
      await applyActionCode(getAuth(), (await response.json()).oobCode);
      await user.reload();
      if (!user.emailVerified) throw Error();
      await user.getIdToken(true);
      setVerified(true);
    } catch {
      setError('Could not verify this local test account. Please retry.');
    } finally {
      setBusy(false);
    }
  }
  async function join(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (busy) return;
    setBusy(true);
    setError('');
    const code = String(new FormData(event.currentTarget).get('code')).trim();
    try {
      const result = await acceptInvitation(await user.getIdToken(), { code });
      if (event.target instanceof HTMLFormElement) event.target.reset();
      onJoined(result.business_id);
    } catch (e) {
      setError(
        message(e, 'Check the invited email and code. Used or expired invitations cannot be accepted.'),
      );
    } finally {
      setBusy(false);
    }
  }
  return (
    <form onSubmit={join}>
      <h2>Join a business</h2>
      <p>Signed in as {user.email}</p>
      {!verified && (
        <>
          <p>The local test inbox simulates email verification. No real email is sent.</p>
          <button type="button" disabled={busy} onClick={verify}>
            Verify test email
          </button>
        </>
      )}
      <label>
        Invitation code
        <input name="code" autoComplete="off" required />
      </label>
      <button disabled={busy || !verified}>Join business</button>
      {error && <p role="alert">{error}</p>}
    </form>
  );
}
