# PRD 08 — Merchant interfaces

All five tracers passed locally with synthetic accounts. Each record below contains its file inventory, reproduction commands, test results, screenshots, risks and rollback steps.

| Record | Observed result |
| --- | --- |
| [08.1 · Read a product](tb-08-1.md) | Web and SwiftUI showed Cedar Mug at USD 12.95. Switching stores and revoking access exercised stale responses and denial. |
| [08.2 · Edit on web](tb-08-2.md) | One PATCH changed the price from USD 12.95 to 14.50. iOS and the starter reflected it after refresh. Birch stayed at 23.99. A stale version returned 409. |
| [08.3 · Fulfill on iOS](tb-08-3.md) | The local payment recorder verified USD 36.00 for two candles. Web showed MOBILE-083 after refresh. Recovery and replay produced one shipment event. |
| [08.4 · Restrict staff](tb-08-4.md) | Both clients hid forbidden actions for catalog-only staff. The API denied 15 forged requests. Existing employees retained fulfillment access. |
| [08.5 · Review a draft](tb-08-5.md) | Concurrent approvals yielded one simulated receipt. Rejection, expiry, revocation and stale product state prevented dispatch. No live action ran. |

## Review before merge

Inspect the [contract and authorization changes](architecture/api.md) alongside migrations 202612310001 through 202612310003 and api/local/runtime.sql. The owner contract exercise validated 524 responses. The policy check inventoried 58 API operations and four infrastructure or demo routes. Three migration upgrade tests passed.

- Plan for a table rewrite and lock time from the UUID default. Legacy callers may omit expected_version and overwrite a newer price. Test supported client versions before rollout.
- Cached menus can outlive a role change. Recheck membership and forced RLS with the deployment role. Review older clients before assigning catalog_only.
- Keep simulated receipts separate from live automation. Onboarding rehearsals cannot authorize shipments. The local recorder proves no provider transaction.

For rollback, pause agent approvals, withdraw affected controls and restore compatible API and client builds together. Review catalog_only assignments before reverting role support. Preserve additive schema, audit history and receipts. Never replay shipments during rollback.

## Release status

Operator review remains required. Local browser and simulator checks do not establish production isolation, physical device accessibility, provider behavior or deployment readiness. Keep the human pilot and deferred PRD 05 work paused. The [plan](prd-08-plan.md) lists remaining release gates. See the [review handoff](prd-08-handoff.md) for setup.
