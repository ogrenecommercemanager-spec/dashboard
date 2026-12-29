# PRD 07 — Self-service onboarding and AI catalog creation

**[Local engineering closed](prd-07-closeout.md).** All five local exercises passed. The human walkthrough is deferred and production release remains blocked. The original plan follows.

## Starting point

Use the matching PRD 06 review snapshots, dashboard b1202cd and storefront-starter 3e0c59a, side by side. Merge status is unconfirmed. This Desktop scaffold predates them. In the dashboard snapshot read docs/prd-06-handoff.md and docs/prd-06-closeout.md. Run these baseline checks from its root with the handoff prerequisites and disposable loopback PostgreSQL 17. Confirm the browser test actually ran.

```sh
set -e
export OEM_STARTER="$(cd ../storefront-starter && pwd)"
cmp packages/contracts/storefront.generated.ts "$OEM_STARTER/shop/storefront.generated.ts"
python3 packages/contracts/check_policy.py
cd api
cargo test --locked --offline --test tenant_isolation
OEM_TEST_BROWSER=1 cargo test --locked --offline --test tenant_isolation public_sku -- --nocapture
```

| Dependency | Reuse and boundary |
| --- | --- |
| 03 | Resolve the principal through GET /v1/me and memberships through GET /v1/businesses. Inspect POST /v1/businesses and its transaction before extending creation. Keep synthetic verification local. |
| 04 | Reuse Stripe link, status, webhook and owner test checkout contracts. Buyer checkout and sandbox replay remain open. |
| 05 | Reuse product, inventory and public SKU contracts. Leave deferred commerce work paused. |
| 06 | Use the local provisioning adapter, versioned starter, stable HTTPS API origin and managed-domain simulation. The handoff reports public repositories at review time. Resolve ADR 0001 privacy requirements before merchant provisioning. |
| 10 and 11 | Simulate bounded jobs and failures locally. Require durable recovery, scoped grants and budget enforcement before live generation. Use the unchanged starter. Automated code changes and releases stay off. |

## TB-07.1 — Create once and resume on another device

**Build.** In a fresh browser, sign up as synthetic US owner A, complete a local email challenge and submit a business name. Have POST /v1/onboarding/start reuse the business creation service. For a new business commit the business, owner membership, onboarding_sessions row and first onboarding_step_events entry atomically. Bind the retry key to the principal and request content before a business exists. On a fresh device rediscover the business through the account APIs and load GET /v1/onboarding/state without browser storage.

Complete the profile via POST /v1/onboarding/steps/{step}/complete. Save store settings and optional example references as inert input. Persist current step, version and recoverable errors. Show the next action after reload. Add optional brand uploads through the checked path in 07.2.

**Pass.** Drop the response after commit and retry with the same key. Race two identical submissions. Assert one business, one owner, one session and one event per accepted transition. Reject changed payload under the same key, skipped steps and stale edits. Replay a completed step without advancing twice. Inject a failed transaction and show no partial creation. Device two sees the same ID and step.

Reject unverified, expired, reused or throttled challenges and unsupported countries before creation. Deny B supplying A's ID and a revoked member on read and completion. Separately query as the restricted runtime role with missing and foreign tenant context, then reuse the pooled connection. Verify forced RLS prevents reads and writes.

**Evidence and disable.** Save both browser traces, request IDs, SQL counts and denial assertions. Disable onboarding routes and fixture sign-in while retaining records and existing account access. Real signup, email delivery and identity verification remain release gates.

## TB-07.2 — Turn one photo into an approved listing

**Build.** Upload one product photo with optional description. Quarantine under a tenant-scoped key until type, decoded content, size and malware checks pass. Reuse this path for brand assets. POST /v1/onboarding/catalog-drafts invokes a mock generator. Store the source, generator version and editable suggestion in catalog_drafts. Show the owner an edit screen for name, description, price and stock. Require explicit approval and publication through the catalog service. Check the result on the existing local starter fixture before provisioning a new preview.

**Pass.** Reject unsafe files, foreign keys and unauthorized publication. Verify a draft, rejection or failed generation leaves the public SKU absent. After approval show only the edited listing, once even after retry. Treat asset instructions as data with no tool access. Before dispatch enforce verification, rate limits, identity and business quotas and a separate session allowance. Race the last allowance, retry a timeout and reconcile generation_usage without double charging. Show remaining allowance and a manual edit path when exhausted.

**Evidence and disable.** Save scan outcomes, usage totals, draft history and before/after storefront assertions. Run separate evaluation cases for invented facts and prohibited claims. Keep real AI in controlled beta pending reviewed thresholds and cost limits. Disable generation and pending dispatch while preserving manual drafts and approved products.

## TB-07.3 — Provision one private preview and recover from interruption

**Build.** From the wizard request a private preview with payments incomplete. Persist provisioning_operations with tenant, starter version, idempotency key, correlation ID, provider references and progress. Use the PRD 06 local adapter. Show pending, failed, retry and ready states. Require authorized preview access and keep checkout disabled.

**Pass.** Fail before repository creation, then lose the acknowledgement after creation. Restart the worker, reconcile by operation identity and replay duplicate and late callbacks. Confirm one simulated private repository, one active preview and the approved SKU. Reject foreign or unauthenticated callbacks and preview access. Verify B's artifact and routing stay unchanged. Pause costly work for abandoned sessions, preserve exportable inputs and resume without duplicating resources.

**Evidence and disable.** Capture the operation timeline, resource counts, preview access checks and artifact hashes. Pause dispatch, revoke preview access and retain reconciliation records. Validate actual private hosting, build isolation, recovery, quotas, throughput and cost for 100 stores before live use.

## TB-07.4 — Explain launch blockers and enforce them at checkout

**Build.** Show a server-derived checklist for verified owner, legal pages, contact, tax, shipping, published inventory, Stripe readiness, domain ownership and routing, TLS and smoke tests. Each blocker links to a corrective action. Use simulated Stripe redirects and test DNS. Resume after a failed redirect by reading authoritative status. Require explicit launch intent and recheck gates on launch and checkout requests.

**Domain disclosure.** Explain before selection that the business owns and may transfer the domain, OEM retains the code and manages registration and recurring renewals. Show the proposed one-domain allowance up to $20 annually. Require authorized acceptance of the exact excess for each premium purchase or renewal. Allow existing domains, verify routing before switching and retain preview fallback. A queued renewal requires registrar confirmation. Never purchase automatically. Resolve trial, cancellation and overlapping coverage before promising paid service.

**Pass.** Remove each prerequisite individually. Check the displayed reason, disabled launch and API denial even with stale UI. Exercise a forged redirect, delayed readiness, foreign domain claim, expired certificate and declined premium excess. Restore all checks to enable simulated launch. Revoke readiness afterward and verify checkout closes while preview remains available.

**Evidence and disable.** Save the gate matrix, status transitions and consent records. Disable launch and checkout server-side, stop simulated registration work and restore preview routing.

## TB-07.5 — Run an unassisted pilot and verify iOS continuity

**Build.** Give a tester a clean synthetic account and a goal of publishing one test product and completing a test payment. Time the web journey without coaching. Open iOS midway and after completion with the generated Swift client. Compare business, step, draft status and blockers. Surface sanitized step, last error, retry state and correlation ID to authorized support without database edits.

**Pass.** Resume after interruption, reject stale mobile writes and deny B access on both clients. Confirm one approved listing, one test order and one payment after duplicate delivery. Record elapsed time, retries, abandonment points and help requested. Have support locate an injected blocker using only the support view. A mock payment or owner checkout rehearsal leaves the buyer pilot open until authenticated buyer checkout and sandbox payment are demonstrated.

**Evidence and disable.** Attach anonymized timing notes, web and iOS assertions, support trace, session cost and order/payment reconciliation. Turn off pilot enrollment, pause jobs and disable test checkout. Preserve inputs and audit history.

## Review record for every tracer

Record touched files, revisions, exact commands, executed test counts, results, failures and reruns, redacted evidence, remaining risks and a tested disable procedure in the tracer PR. Run focused service, PostgreSQL, contract and browser tests plus mobile checks where applicable. Repeat Cedar/Birch isolation in both directions. Deterministic failures block advancement.

Keep Axum handlers thin, transactions and rules in services, SQL in repositories. Enforce membership and capability plus transaction-local forced RLS. Test additive migrations on fresh and upgraded databases. Update OpenAPI and regenerate TypeScript and Swift together. Retain additive data on rollback. Shared backend, identity, payment and schema changes require operator review. No real accounts, merchant records, spending, external provisioning or deployments are authorized by this plan.
