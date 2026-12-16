// Exercise the same generated module used by the dashboard through its Vite proxy.
import { updateProduct, staffPolicyV1 } from '../dashboard/src/catalog.generated.ts';
import { readFileSync } from 'node:fs';
import assert from 'node:assert/strict';
const request = globalThis.fetch;
globalThis.fetch = (path, options) => request(new URL(path, 'http://127.0.0.1:15131'), options);
const { business, product, cases } = JSON.parse(readFileSync(0, 'utf8'));
for (const { token, role, input, expected } of cases) {
  const permissions = staffPolicyV1[role] ?? [];
  assert.equal(permissions.includes(input.name ? 'catalog.edit' : 'catalog.price'), expected === 'OK');
  let code = 'OK';
  try {
    const saved = await updateProduct(token, business, product, input);
    for (const [field, value] of Object.entries(input)) assert.equal(saved[field], value);
  } catch (error) {
    code = error.code;
  }
  assert.equal(code, expected, role);
}
