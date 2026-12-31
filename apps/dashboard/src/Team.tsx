import { RequestError } from './RequestError';
import { Ownership } from './Ownership';
import { useState, useEffect, type FormEvent } from 'react';
import { getAuth, applyActionCode, sendEmailVerification, type User } from 'firebase/auth';
import {
  acceptInvitation,
  inviteStaff,
  listInvitations,
  listMembers,
  changeRole,
  removeMember,
  type Membership,
  staffPolicyV1,
  type Invitation,
} from './catalog.generated';

export function staffLabel(role: string) {
  return role === 'catalog_only' ? 'Catalog only' : role;
}

function message(err: unknown, text: string) {
  const id = (err as { request_id?: string })?.request_id;
  return id ? text + ' Request ID ' + id : text;
}

export function Team({
  token,
  business,
  role,
  ownEmail,
  onDenied,
}: {
  onDenied: (reason:unknown) => void;
  ownEmail: string | null;
  token: string;
  business: string;
  role: string;
}) {
  const permissions = staffPolicyV1[role] ?? [];
  const [members, setMembers] = useState<Membership[]>([]);
  const [confirm, setConfirm] = useState<{ member: Membership; role?: string }>();
  const [notice, setNotice] = useState('');
  const [rows, setRows] = useState<Invitation[]>([]);
  const [error, setError] = useState('');
  const [copied, setCopied] = useState(false);
  const [code, setCode] = useState('');
  const [busy, setBusy] = useState(false);
  const [refresh, setRefresh] = useState(0);
  useEffect(() => {
    let current = true;
    Promise.all([listInvitations(token, business), listMembers(token, business)])
      .then(([data, roster]) => {
        if (current) {
          setRows(data);
          setMembers(roster);
        }
      })
      .catch((e) => {
        if (!current) return;
        if (e?.code === 'FORBIDDEN') return onDenied(e);
        setError(message(e, 'Could not refresh the team.'));
      });
    return () => {
      current = false;
    };
  }, [business, token, refresh]);
  async function manage() {
    if (!confirm || busy) return;
    setBusy(true);
    setError('');
    setNotice('');
    const { member, role: next } = confirm;
    try {
      const saved = next
        ? await changeRole(token, business, member.id, { role: next })
        : await removeMember(token, business, member.id);
      setMembers((old) =>
        old.map((m) => (m.id === saved.id ? saved : m)).filter((m) => m.status === 'active'),
      );
      setNotice(next ? 'Role changed to ' + staffLabel(saved.role) + '.' : 'Access removed.');
      setRefresh((v) => v + 1);
    } catch (e) {
      if ((e as { code?: string })?.code === 'FORBIDDEN') return onDenied(e);
      setError(message(e, 'Could not confirm the change. Refresh the team before retrying.'));
    } finally {
      setBusy(false);
      setConfirm(undefined);
    }
  }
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
      if ((e as { code?: string })?.code === 'FORBIDDEN') return onDenied(e);
      setError(message(e, 'Could not issue this invitation. Check the email and your permissions.'));
    } finally {
      setBusy(false);
    }
  }
  return (
    <section>
      <h2>Team</h2>
      <h3>Active staff</h3>
      <button
        disabled={busy}
        onClick={() => {
          setNotice('');
          setConfirm(undefined);
          setError('');
          setRefresh((v) => v + 1);
        }}
      >
        Refresh team
      </button>
      {notice && <p role="status">{notice}</p>}
      {members.length === 0 && <p>No active staff.</p>}
      {members.map((member) => (
        <div key={member.id} className="invite-row">
          <div>
            <strong>{member.email}</strong>
            <div>{member.role === 'admin' ? 'Admin' : member.role === 'employee' ? 'Employee' : staffLabel(member.role)}</div>
          </div>
          {confirm?.member.id === member.id ? (
            <div>
              <p>
                {confirm.role
                  ? 'Change the role for ' + member.email + ' to ' + staffLabel(confirm.role) + '?'
                  : 'Remove access for ' + member.email + '? Their next request will be denied.'}
              </p>
              {member.role === 'admin' && <p>Pending invitations they issued will be cancelled.</p>}
              <button disabled={busy} onClick={manage}>
                {confirm.role ? 'Confirm change' : 'Confirm removal'}
              </button>
              <button disabled={busy} onClick={() => setConfirm(undefined)}>
                Cancel
              </button>
            </div>
          ) : (
            <div>
              {permissions.includes('staff.change') &&
                [['catalog_only', 'Catalog only'], ['employee', 'Employee'], ['admin', 'Admin']]
                  .filter(([next]) => next !== member.role)
                  .map(([next, label]) => (
                    <button key={next} disabled={busy} onClick={() => setConfirm({member, role: next})}>
                      Make {label}
                    </button>
                  ))}
              {permissions.includes('staff.remove.' + member.role) && (
                <button className="remove" disabled={busy} onClick={() => setConfirm({ member })}>
                  Remove access
                </button>
              )}
            </div>
          )}
        </div>
      ))}
      {permissions.includes('ownership.manage') && (
        <Ownership
          token={token}
          business={business}
          refresh={refresh}
          onDenied={onDenied}
          onChange={(text) => {
            setNotice(text);
            setConfirm(undefined);
            setRefresh((v) => v + 1);
          }}
        />
      )}
      <h3>Invite staff</h3>
      <form onSubmit={invite}>
        <label>
          Staff email
          <input name="email" type="email" required maxLength={254} />
        </label>
        <label>
          Staff role
          <select name="role">
            <option value="employee">Employee · Edit catalog content and fulfill orders</option>
            {permissions.includes('staff.invite.catalog_only') && (
              <option value="catalog_only">Catalog only · Edit product details without pricing</option>
            )}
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
      {error && <RequestError text={error}/>}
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
            {staffLabel(r.role)} · {r.status}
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
      {error && <RequestError text={error}/>}
    </form>
  );
}
