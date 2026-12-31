import { Onboarding } from './Onboarding';
import { FulfillmentPanel } from './FulfillmentPanel';
import {Pricing} from './Pricing';
import { RequestError, requestRef } from './RequestError';
import {AccountClosure} from './Ownership';
import { useEffect, useState, useMemo, type FormEvent } from 'react';
import { initializeApp } from 'firebase/app';
import { initializeAuth, inMemoryPersistence, connectAuthEmulator, onIdTokenChanged,
  createUserWithEmailAndPassword, signInWithEmailAndPassword, signOut, type User } from 'firebase/auth';
import { staffPolicyV1, getMe, listBusinesses, createBusiness, type Business } from './catalog.generated';
import {Team, Join, staffLabel} from './Team';
import { Catalog } from './Catalog';
import {OfferPreview} from './OfferPreview';
import {Payments} from './Payments';
import './owner.css';

function start() {
  const app = initializeApp({projectId: 'demo-oem-031', apiKey: 'demo-only'});
  const auth = initializeAuth(app, {persistence: inMemoryPersistence});
  connectAuthEmulator(auth, 'http://127.0.0.1:19099', {disableWarnings: true});
  return auth;
}
let session: ReturnType<typeof start> | undefined;

export function Owner() {
  const auth = session ??= start();
  const [identity, setIdentity] = useState<{user:User} | null>(null);
  const user = identity?.user;
  const [error, setError] = useState('');
  const [busy, setBusy] = useState(false);
  useEffect(() => onIdTokenChanged(auth, user => setIdentity(user ? {user} : null)), [auth]);

  async function enter(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    const form = new FormData(event.currentTarget);
    const action = (event.nativeEvent as SubmitEvent).submitter?.getAttribute('value');
    const login = action === 'new' ? createUserWithEmailAndPassword : signInWithEmailAndPassword;
    setBusy(true);
    setError('');
    try {
      await login(auth, String(form.get('email')).trim(), String(form.get('password')));
    } catch {
      setError('Could not access this account. Check your details and the local emulator.');
    } finally { setBusy(false); }
  }

  return <main className="owner" key={user?.uid ?? "signed-out"}>
    <header><strong>OEM</strong><small>Local test workspace</small>
      {user && <button onClick={() => signOut(auth)}>Sign out</button>}
    </header>
    {!identity && new URLSearchParams(location.search).has('stripe') &&
      <p>Return to your original dashboard tab and refresh payments. Only verified Stripe status can enable test payments.</p>}
    {identity ? (import.meta.env.DEV && import.meta.env.VITE_ONBOARDING === '1' ? <Onboarding user={identity.user} /> : <Workspace session={identity} />) :
      <form onSubmit={enter}>
        <h1>Workspace sign-in</h1>
        <p>Use a disposable email and password for this local demo.</p>
        <label>Email<input name="email" type="email" autoComplete="off" required /></label>
        <label>Password<input name="password" type="password" minLength={6} required /></label>
        <button disabled={busy}>Sign in</button>
        <button disabled={busy} value="new">Create account</button>
        {error && <RequestError text={error}/>}
      </form>}
  </main>;
}

function Workspace({ session }: {session: {user: User}}) {
  const {user} = session;
  const [account, setAccount] = useState<{id:string; token:string; stores:Business[]}>();
  const [accessNotice, setAccessNotice] = useState('');
  const [selectedId, setSelectedId] = useState<string>();
  const [error, setError] = useState('');
  const [busy, setBusy] = useState(false);
  const [retry, setRetry] = useState(0);
  const active = useMemo(() => {
    const store = account?.stores.find(s => s.id === selectedId) ?? account?.stores[0];
    return account && store ? {id:store.id, role:store.role, label:store.name, token:account.token} : undefined;
  }, [account, selectedId]);

  function report(e: unknown) {
    if ((e as {code?:string})?.code === 'ACCOUNT_CLOSED') {
      setError('This platform account is closed. Sign out to use a different account.'+requestRef(e));
      return;
    }
    const ref = (e as {request_id?:string})?.request_id;
    setError('Could not confirm the result. Please retry.' + (ref ? ' Request ID ' + ref : ''));
  }
  useEffect(() => {
    let current = true;
    async function open() {
      const token = await user.getIdToken();
      const {id} = await getMe(token);
      const stores = await listBusinesses(token);
      if (current) {
        setAccount({id,token,stores});
      }
    }
    open().catch(e => { if (current) report(e); });
    return () => { current = false; };
  }, [session,retry]);

  function refreshAccess(denied=false, reason?:unknown) {
    if (denied && active && account) {
      sessionStorage.removeItem('owner-order:' + account.id + ':' + active.id);
    }
    setAccessNotice(denied ? 'Your access changed. The previous action was denied.'+requestRef(reason) : '');
    setAccount(undefined);
    setError('');
    setRetry(value=>value+1);
  }
  async function create(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (!account || busy) return;
    const name = String(new FormData(event.currentTarget).get('name')).trim();
    if (!name) return setError('Enter a business name.');
    setBusy(true);
    setError('');
    const slot = 'owner-create:' + account.id + ':' + name;
    try {
      const key = sessionStorage.getItem(slot) ?? crypto.randomUUID();
      sessionStorage.setItem(slot,key);
      const token = await user.getIdToken();
      const created = await createBusiness(token,key,{name});
      const stores = await listBusinesses(token);
      const selected = stores.findIndex(s => s.id === created.id);
      if (selected < 0) throw Error();
      sessionStorage.removeItem(slot);
      setSelectedId(created.id);
      setAccount({...account,token,stores});
    } catch (e) { report(e); }
    finally { setBusy(false); }
  }
  const reviewId=new URLSearchParams(location.search).get('review');
  if(account && reviewId)return <Pricing key={reviewId} token={account.token} business={reviewId}/>;
  return <>
    {error && <RequestError text={error}/>}
    {accessNotice && <RequestError text={accessNotice}/>}
    {!account ? error ? <button onClick={() => {setError(''); setRetry(retry+1);}}>Retry</button> :
      <p role="status">Opening your workspace…</p> :
      active ? <>
        <h1>{active.label}</h1>
        {account.stores.length > 1 && <label>Business<select value={active.id} onChange={e => setSelectedId(e.target.value)}>
          {account.stores.map(store => <option key={store.id} value={store.id}>{store.name}</option>)}
        </select></label>}
        <p>{user.email} · {staffLabel(active.role)}</p>
        <button onClick={()=>refreshAccess()}>Refresh access</button>
        {staffPolicyV1[active.role]?.includes('payments.settings') &&
          <>
            <Payments key={active.id} token={active.token} business={active.id}/>
            <OfferPreview key={`preview-${active.id}`}/>
            <Pricing key={`terms-${active.id}`} token={active.token} business={active.id}/>
          </>}
        {staffPolicyV1[active.role]?.includes('orders.fulfill') &&
          <FulfillmentPanel key={`fulfillment-${active.id}`} token={active.token} business={active.id} onDenied={reason=>refreshAccess(true,reason)} />}
        <Catalog onDenied={reason=>refreshAccess(true,reason)} key={`catalog-${active.id}`} active={active} principal={account.id} />
        {staffPolicyV1[active.role]?.includes('staff.invite.employee') &&
          <Team onDenied={reason=>refreshAccess(true,reason)} ownEmail={user.email} key={`team-${active.id}`} token={active.token} business={active.id} role={active.role}/>}
      </> : <form onSubmit={create}>
        <h1>Create your business</h1>
        <label>Business name<input name="name" required maxLength={100} /></label>
        <button disabled={busy}>{busy ? 'Creating…' : 'Create business'}</button>
      </form>}
    {account && <Join key={active?.id} user={user} onJoined={id=>{setSelectedId(id);setError('');setAccount(undefined);setRetry(v=>v+1);}}/>}
    {account && <AccountClosure id={account.id} token={account.token} email={user.email}/>}
  </>;
}
