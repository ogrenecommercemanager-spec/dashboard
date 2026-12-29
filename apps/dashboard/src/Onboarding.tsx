import {DraftReview} from './DraftReview';
import { useEffect, useState, type FormEvent } from 'react';
import { applyActionCode, getAuth, sendEmailVerification, type User } from 'firebase/auth';
import { getMe, listBusinesses, issueChallenge, startOnboarding, getOnboarding,
  completeOnboardingStep, type Business, type OnboardingState } from './catalog.generated';

const zones = ['America/New_York', 'America/Chicago', 'America/Denver', 'America/Los_Angeles',
  'America/Phoenix', 'America/Anchorage', 'Pacific/Honolulu', 'UTC'];

export function Onboarding({ user }: {user: User}) {
  const [stores, setStores] = useState<Business[]>();
  const [selected, select] = useState('');
  const [state, setState] = useState<OnboardingState>();
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');
  const [reload, refresh] = useState(0);
  const [verified, setVerified] = useState(user.emailVerified);
  const slot = 'onboarding:' + user.uid;
  useEffect(() => {
    let current = true;
    async function resume() {
      const token = await user.getIdToken();
      await getMe(token);
      const owners = (await listBusinesses(token)).filter(s => s.role === 'owner');
      if (!current) return;
      setStores(owners);
      const id = selected || owners[0]?.id;
      if (!id || !verified) return;
      const progress = await getOnboarding(token, id);
      if (current) setState(progress);
    }
    resume().catch(() => { if (current) setError('Could not load setup. Check your access and retry.'); });
    return () => { current = false; };
  }, [user, selected, verified, reload]);

  async function run(action: () => Promise<void>) {
    setBusy(true);
    setError('');
    try { await action(); }
    catch (e) {
      const code = (e as {code?:string}).code;
      setError(code === 'RATE_LIMITED' ? 'Too many attempts. Try again in a minute.' :
        'Could not confirm setup. Retry with the same details or reload your progress.');
    } finally { setBusy(false); }
  }
  async function verify() {
    await sendEmailVerification(user);
    const response = await fetch('/__test/inbox', {method:'POST',
      headers: {Authorization: 'Bearer ' + await user.getIdToken()}});
    if (!response.ok) throw Error();
    await applyActionCode(getAuth(), (await response.json()).oobCode);
    await user.reload();
    await user.getIdToken(true);
    setVerified(user.emailVerified);
  }
  function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    const data = new FormData(event.currentTarget);
    void run(async () => {
      const token = await user.getIdToken();
      if (state) {
        setState(await completeOnboardingStep(token, state.business_id, 'profile', {
          version:state.version, timezone:String(data.get('timezone')), reference:String(data.get('reference')).trim()
        }));
        return;
      }
      const name = String(data.get('name')).trim();
      if (!name) throw Error();
      const saved = sessionStorage.getItem(slot);
      const attempt = saved ? JSON.parse(saved) : {key:crypto.randomUUID(), ticket:(await issueChallenge(token)).id};
      sessionStorage.setItem(slot, JSON.stringify(attempt));
      try {
        const business = await startOnboarding(token, attempt.key, {name,country:'US',challenge_id:attempt.ticket});
        sessionStorage.removeItem(slot);
        select(business.id);
      } catch (e) {
        if ((e as {code?:string}).code === 'FORBIDDEN') sessionStorage.removeItem(slot);
        throw e;
      }
    });
  }
  return <>
    <h1>Set up your store</h1>
    {error && <p role="alert">{error} <button onClick={() => {setError(''); refresh(n => n+1);}}>Reload progress</button></p>}
    {!verified ? <>
      <p>Verify {user.email} using the simulated inbox. No email will be sent.</p>
      <button disabled={busy} onClick={() => run(verify)}>Verify test email</button>
    </> : stores?.length === 0 ? <form onSubmit={submit}>
      <label>Business name<input name="name" required maxLength={100}/></label>
      <label><input type="checkbox" required/> My business is based in the United States</label>
      <button disabled={busy}>Create business</button>
    </form> : <>
      {stores && stores.length > 1 && <label>Business<select value={selected || stores[0].id}
        onChange={e => {setState(undefined);setError('');select(e.target.value);}}>
        {stores.map(s => <option key={s.id} value={s.id}>{s.name}</option>)}</select></label>}
      <h2>{stores?.find(s => s.id === state?.business_id)?.name}</h2>
      {state?.current_step === 'profile' && <form onSubmit={submit}>
        <h3>Store profile</h3>
        <label>Store time zone<select name="timezone">{zones.map(z => <option key={z}>{z}</option>)}</select></label>
        <label>Example or inspiration (optional)<input name="reference" maxLength={500}/></label>
        <button disabled={busy}>Save profile</button>
      </form>}
      {state?.current_step === 'catalog' && <p role="status">Profile saved · {state.timezone}. Next, add your first product.</p>}
      {state && ["catalog","preview","launch","pilot","rehearsed"].includes(state.current_step) && <DraftReview step={state.current_step} key={state.business_id} user={user} business={state.business_id}/>}
    </>}
  </>;
}
