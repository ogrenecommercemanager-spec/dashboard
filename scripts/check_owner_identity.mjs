// Disposable Firebase Auth emulator only. Never send credentials to a remote host.
import { randomUUID } from 'node:crypto';

const base = 'http://127.0.0.1:19099/identitytoolkit.googleapis.com/v1/accounts:';
async function request(action, data, expected = 200) {
  const response = await fetch(base + action + '?key=demo-only', {
    method: 'POST', redirect: 'error', signal: AbortSignal.timeout(5000),
    headers: {'Content-Type': 'application/json'}, body: JSON.stringify(data)
  });
  if (response.status !== expected) throw Error(action + ' returned ' + response.status);
  return response.json();
}

async function signIn() {
  const credentials = {
    email: randomUUID() + '@example.invalid', password: randomUUID(), returnSecureToken: true
  };
  const created = await request('signUp', credentials);
  const login = await request('signInWithPassword', credentials);
  if (!login.idToken || !login.localId || created.localId !== login.localId)
    throw Error('Account identity changed on sign-in');
  const claims = JSON.parse(Buffer.from(login.idToken.split('.')[1], 'base64url'));
  // Inspect test data only. Decoding a token does not authenticate it.
  if (claims.aud !== 'demo-oem-031' || claims.sub !== login.localId)
    throw Error('Unexpected emulator project or subject');
  const rejected = await request('signInWithPassword', {...credentials, password: randomUUID()}, 400);
  if (rejected.idToken) throw Error('Unexpected session on failed sign-in');
  return login.localId;
}

if (await signIn() === await signIn()) throw Error('Expected distinct test accounts');
console.log('PASS: distinct Firebase test identities, stable sign-ins and rejected incorrect passwords');
