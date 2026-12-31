# PRD 08 — Merchant dashboard and SwiftUI app

**All five tracers passed locally.** See the [closeout](prd-08-closeout.md) for actual fixtures and results. Run one tracer at a time. A failed or missing acceptance check blocks the next tracer. Fix failures, add regression coverage and rerun before advancing.

## Starting point

Use the [merchant handoff](prd-08-handoff.md), [API guide](architecture/api.md) and [onboarding closeout](prd-07-closeout.md). The baseline was 6e3b216, included in PR #13.

Use synthetic accounts, a migrated disposable database, the restricted API role and two businesses. Give one owner access to both for switching and another access only to A for denial tests. Keep the human pilot, deferred PRD 05 work, live providers and deployments paused.

## TB-08.1 — View the same product on web and iOS

**Build.** Follow [owner setup](tb-03-1.md) and [client parity](tb-03-5.md). Start demo auth on 19099 and API on 18031. Seed A with a published USD product such as Cedar Mug at 1295 cents and B with a different name and price. Record IDs, names, currency and integer amounts independently of the screens.

Run from the dashboard review repository with dependencies installed and DEVICE set to an available iPhone simulator. Use separate terminals and normal merchant mode. Parity mode can write data.

```sh
(cd apps/dashboard && unset VITE_ONBOARDING VITE_PILOT && VITE_OWNER=1 OEM_API=http://127.0.0.1:18031 node_modules/.bin/vite --host 127.0.0.1 --port 15131 --strictPort)
bash apps/ios/run.sh "$DEVICE"
```

**Pass.** Sign in as the same owner and select A twice, once per client. Trace both generated `listProducts` calls to `GET /v1/products`. Assert the authorized JSON row matches the fixture by ID, name, currency and minor units. Assert both screens show Cedar Mug at $12.95. Exercise loading, empty results, network failure and retry. Switch to B during a delayed A response and discard late rows. Forge B's scope as A-only, then revoke A access and refresh. Require server denial and clear cached rows on both clients.

**Evidence and disable.** Attach the contract assertion, two sanitized screenshots, browser and simulator results and denial traces. Run the verification checks below. Disable the owner entry point and restore the previous compatible mobile build if reads regress.

## TB-08.2 — Edit once on web and refresh iOS and the storefront

**Build.** Open A's published product on both devices. Change its price to 1450 cents on web through generated `updateProduct` and one `PATCH /v1/products/{id}`. Refresh iOS and the [matching starter](prd-06-handoff.md) through `getPublicProduct`. Use the corresponding cedar or birch fixture, or `shop-<draft UUID>` and SKU `FIRST` for a guided shop.

**Pass.** Count one mutation and verify $14.50 on all three surfaces without republishing. B stays unchanged. Reject negative prices, foreign IDs and revoked access. Open two editors at the same revision and save one first. Require a server conflict for the stale save and offer reload. The current ProductChanges body has no revision field. Verify the precondition mechanism and add a reviewed compatible contract if missing. Simulate a lost response and reconcile by reading back before retrying. Show pending status while offline.

**Evidence and disable.** Capture the request count, before/after reads, conflict and reload, plus both storefront isolation checks. Disable editing while retaining reads. Correct any accepted bad value through an authorized version-checked edit.

## TB-08.3 — Ship one paid sandbox order from iOS

**Build.** Reuse [payment-gated fulfillment](tb-05-4.md). Select an eligible unshipped A order with server-verified sandbox payment and a separate unpaid control. Stop if valid payment evidence is unavailable. Never use onboarding_rehearsals. Read with `getFulfillment`, submit shipment and synthetic tracking via `recordFulfillment` at `/v1/orders/{id}/fulfillment`, then refresh web.

**Pass.** Both clients show the same persisted shipment after relaunch. Verify one transition and one shipment audit event for the correct actor, store and order. Race duplicate submissions and retry after a dropped response. No second shipment or audit event may occur. Reject unpaid, unauthorized, revoked and foreign-order requests on the server without state changes.

**Evidence and disable.** Save payment eligibility, mobile action, refreshed web state, audit counts and negative tests. Disable shipment submission and preserve status reads. Reconcile ambiguous outcomes before any further action.

## TB-08.4 — Limit an employee to catalog work

**Build.** The existing employee can edit catalog and fulfill orders. Review a narrower capability assignment before relying on it. Preserve existing grants during rollout. Give a synthetic employee catalog-only access in A and no access in B. Drive both menus and deep links from current server permissions.

**Pass.** Verify catalog viewing and editing on both clients. Hide fulfillment, staff administration, restricted settings and approval controls. Exercise direct links and forged requests for each forbidden action. Assert server denial and unchanged records. Repeat after revoking access and switching stores with requests in flight. Confirm a separately authorized owner retains access.

**Evidence and disable.** Attach a role-by-action matrix comparing web, iOS and API outcomes. Disable the new assignment and restricted sessions if permissions diverge. Never fall back to broader employee access.

## TB-08.5 — Review and approve one scoped agent change

**Build.** Coordinate task identity and grants with PRD 10 and deployment policy with PRD 11. Use a local proposed storefront copy edit. Show store, actor, risk, exact diff, revision and durable job status on both clients. Bind an authorized human decision to the tenant, task and immutable revision. Recheck scope, current permission and policy before simulated dispatch.

**Pass.** Approve on web and refresh iOS, then reverse direction with a fresh proposal. Require the same policy outcome, one decision audit trail and at most one dispatch per approved change. Reject a proposal and verify no dispatch. Block changed revisions, expired grants, revoked reviewers, cross-store attempts and over-budget jobs. Replay approvals without duplicate effects. Suppress push and recover status by refresh. Shared code or schema changes still require operator review.

**Evidence and disable.** Save sanitized diffs, decision and job IDs, policy outcomes and dispatch counts. Disable approvals and pause dispatch while retaining history. Keep live automation off.

## Verification and review for each tracer

- Run focused service, database, contract, browser and simulator checks. Follow the API guide's verification commands against disposable services. Run `python3 packages/contracts/generate.py` and check both generated clients for drift against the reviewed contract. Run `swiftc -typecheck packages/contracts/Catalog.swift` and `(cd apps/dashboard && npm run build && npx playwright test)`. Confirm tests executed and capture actual simulator assertions.
- Verify active membership and capability on the server plus forced transaction-local RLS under the restricted role. Test both tenant directions, missing context and pooled connection reuse. Keep handlers thin, rules in services and SQL in repositories.
- Record revisions, touched files, exact commands, test counts, results, failures and reruns, sanitized logs, correlation IDs, remaining risks and tested rollback in each review. Exclude tokens and personal data. Preserve audit records and additive migrations. Require operator review for shared backend, identity, payment and database changes.

## Remaining release gates

Track these separately from the five demonstrations.

- Verify dashboard summaries against commerce records, pagination and filters for products, orders and jobs, plus staff, settings, Stripe readiness and launch parity.
- Test responsive layouts, keyboard and VoiceOver navigation, session expiry, typed errors, offline recovery and concurrent edits across critical flows.
- Verify alerts, device token revocation, durable task recovery, activity timeline, AI chat entry, support and sanitized telemetry.
- Check supported older app versions, compatibility and CI drift enforcement, credential scans, cost limits and App Store readiness. Keep critical API security fixes independently releasable. Record unresolved provider costs and safety constraints before enabling paid operations.
