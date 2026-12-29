# PRD 06 — Storefront starter, domains and independent deployments

**Historical plan.** All six local checkpoints passed. See the [closeout](prd-06-closeout.md) for results. The original PRD defines five tracers. The handoff, ADR 0002 and the API failover addendum require 06.1a before provisioning. Run these in order. Stop on failure, fix the cause and add a regression test before advancing.

Use the PRD 05 closeout and generated public client from the reviewed successor to codex/tb058 (reference snapshot cca4976). Verify merge and baseline before implementation. The earlier Desktop scaffold lacks these prerequisites. Keep PRD 05 deferred work paused. Use synthetic Cedar (A) and Birch (B), disposable local processes, local assets and fake providers. No real merchant repositories, account changes, spending, public DNS, certificate issuance or deployments are authorized by this plan.

## Routing proposal for review before 06.1

Platform engineering would run a loopback HTTPS reverse proxy at one stable API origin per environment, with two compatible Rust processes sharing one disposable PostgreSQL database and idempotency records. This covers process failure only. Host, proxy, certificate and database failures can affect both paths. Estimated incremental provider cost is $0 locally. Production provider, standby cost and budget owner remain open.

Proposed local test settings, subject to review

- Probe each destination directly every 2 seconds with a 1-second timeout. Require readiness, matching environment, API major, tenant mapping, permission policy, authoritative database and a successful synthetic write check before eligibility. Liveness alone cannot qualify a destination.
- Remove after two consecutive failures. Target successful new reads on an eligible backup within 6 seconds of fault injection. Bound each logical read to 4 seconds including at most one retry across proxy and client combined for a transient connection failure or timeout. Never retry denials, validation errors, conflicts or rate limits.
- Require five consecutive healthy probes and a successful canary before controlled return. Target return within 15 seconds of stable recovery. Reset the count on failure. Allow manual pinning to a verified healthy destination or maintenance mode. Never replay writes at the proxy.

## TB-06.1 — Browse two stores from one versioned starter

**Start here.** From api/ on the PRD 05 baseline, configure a disposable test DATABASE_URL, dashboard dependencies, browser and contract tools. Run the existing regression and confirm the browser case actually executed.

```sh
OEM_TEST_BROWSER=1 cargo test --locked --offline --test tenant_isolation public_sku -- --nocapture
```

**Build.** Produce two independent React, TypeScript and Vite builds from one starter version. Bind each host to its expected public alias, title and fixture SKU. Use the shared generated client with PUBLIC_API_BASE_URL for GET /v1/storefront/product?store=...&sku=... . Verify absolute origin resolution. This is one published SKU per store. Keep merchant credentials, private catalog routes and backend addresses out of the browser.

**Pass.** Automate desktop and mobile checks for distinct titles, names, USD prices, availability, keyboard navigation, responsive optimized images with alt text and page metadata. Reject swapped host/config bindings before rendering. Exercise missing, unpublished and mismatched pairs, back navigation and warm caches. Inspect network responses and assets for foreign content or private fields. A public alias selects content and grants no permissions. Verify CSP, scan both bundles for secrets and show a safe unavailable state on timeout.

**Evidence and disable.** Save baseline output, browser assertions, screenshots, request IDs and both artifact hashes. Stop local sites and proxy without changing catalog or orders.

## TB-06.1a — Keep both stores working through API process loss

**Build.** Keep both browser sessions open with store-scoped carts. Route through the reviewed proxy. Use a separate authorized synthetic order client for mutation tests until buyer checkout exists.

**Pass.** Run every row with the same origin and unchanged storefront hashes.

| Inject | Required observation |
| --- | --- |
| Healthy primary, then kill it. Repeat with live but unready primary | Both stores retain correct data. New reads meet the failover target without refresh, rebuild or DNS edit. |
| Wrong environment, incompatible build or stale data source | Exclude backup before forwarding credentials or business data. Invalid tenant and permission checks stay denied on either valid path without retry. |
| Drop an order response after commit, then switch | Reconcile through backup with identical key and payload, fresh request ID per attempt. Count one order, one logical line set and one outbox event. |
| Stop both processes or interrupt shared database | Reachable proxy returns safe 503. Preserve cart and pending key. Suppress stale availability, checkout and payment. Recovery never auto-submits. |
| Flap and restore primary | Stay on backup until threshold and canary pass. Measure controlled return and verify no loop, duplicate or leak. |
| Exercise operator override | Pin a healthy destination, then enter maintenance. Preserve stable address and stored requests. |

**Evidence and disable.** Record injection and recovery timestamps, destination, reason, release, request IDs, database counts, hashes and override results. Revert proxy policy to a verified healthy pin or maintenance. Repeat lost-response testing with sandbox payments when available before enabling payments.

## TB-06.2 — Provision a private storefront from admin

**Build.** An authorized admin selects a business and starter version. Create a private repository through a local provider double, inject only public per-environment configuration and a versioned client, build without credentials and open an isolated preview. Persist business, repository, starter version, preview domain and nullable primary domain. Return provisioning status and preview URL for PRD 07.

**Pass.** Provision A and B. Verify private visibility in the fake provider, correct ownership, separate preview origins, no shared cookies or cache, no indexing and no production API access. Repeat a request and resume after a simulated build failure without duplicating repositories or bindings. Reject unauthorized, revoked and cross-business actions before provider calls. Scan history, logs and bundles for secrets. Confirm build code cannot access deployment credentials.

**Evidence and disable.** Save redacted manifests, provider call counts, access tests and preview screenshots. Disable provisioning, revoke preview routes and retain failed job records for reconciliation. Validate actual provider privacy separately before live use.

## TB-06.3 — Promote one store’s header independently

**Build.** Change only Cedar’s header on a branch. Limit AI edits to approved frontend paths. Reject workflow, backend and secret changes. Run checks in an unprivileged build, then use a separate trusted release step. Promote the checked immutable artifact through preview, staging and a simulated production target. Bind environment-specific public configuration separately and verify it at each target.

**Pass.** Refuse a mismatched business, digest or failed check. Compare Birch’s routes, asset hashes and active release before and after. Verify Cedar’s header, mobile navigation, keyboard access, SEO, CSP and secret scan. Add an item and follow the shared API’s authenticated checkout redirect to an allowed test destination. Reject foreign redirects, stale prices and unavailable API. If buyer authorization is unavailable, demonstrate a fixture redirect and keep live checkout blocked. Never embed merchant credentials.

**Evidence and disable.** Retain actor, business, repo, commit, starter version, digest, check results, environment URLs and active release history. Restore Cedar’s prior healthy artifact and config only. Give PRD 11 the tested edit boundaries and release checks.

## TB-06.4 — Include a managed domain in the subscription

The business owns the domain and is the registrant. OEM manages registration, DNS, HTTPS and renewals and pays the registrar. The subscription covers one registered domain up to **$20 USD per year**. The business can connect an existing domain or request a transfer out. OEM retains ownership of the storefront code. Use a fake registrar, payment service, resolver, certificate service, clock and alert inbox.

### 1. Select and register within budget

Count registered names separately from hostnames such as www and shop. Show the operator gross registrar costs, OEM commitments, business contributions and upcoming charges.

- Quote registration and expected annual renewal separately, including mandatory fees and taxes. For each covered year OEM contributes up to 2,000 cents of actual cost. The business pays only the excess. Recheck before purchase. Block unsupported terms, uncertain costs, currency mismatches and stale quotes.
- Require OEM permission for premium names. For any overage, obtain an authorized business owner's explicit acceptance of the itemized amount before charging. Tie approval to the business, domain, term, price and operation. A changed quote requires fresh approval. Show future renewal estimates separately. Registration consent never authorizes a future overage.
- Confirm overage payment before committing registrar funds. On a confirmed purchase failure, refund the contribution. Reconcile unknown outcomes before retrying or refunding. Require a provider-enforced price limit or reviewed manual purchase if the final charge cannot be bounded.
- Test $20.00 fully covered, $20.01 requiring one cent of consented payment and a $75 premium registration requiring OEM permission plus $55 from the business. A $1 introductory year with a $40 renewal must disclose the projected $20 renewal contribution without collecting it upfront. Reject missing or foreign approvals, changed quotes and declined payments. Concurrent submissions produce one registration and at most one contribution.
- Keep registrar credentials server-side. Record business, registration ID, registrant, payer, renewal manager, quote, approvals and receipts separately from routing. Define trial eligibility, cancellation timing and overlapping registration costs before live purchase. Never release a name automatically on cancellation or missed subscription payment.

### 2. Connect, add aliases and switch safely

**Build.** Through admin UI, claim a synthetic hostname, issue a business-bound DNS challenge, verify it with a fake resolver and simulate certificate issuance. Persist unique normalized hostname, owning storefront, verification and TLS state. Activate only after proof, valid certificate and HTTPS health. Retain the preview route.

For OEM-managed DNS, automate the challenge and required records. For an existing externally managed name, show the exact records and verification status. Display who renews it until an authorized registrar transfer or management handoff is confirmed. A CNAME can point a subdomain at a hosting target. It does not transfer registration or switch the canonical URL. Preserve unrelated DNS records including email settings.

Exercise adding www, then moving Cedar from one registered name to another. Keep the old site serving until the new hostname passes checks. Switch the canonical URL, preserve paths and query strings in redirects from the still-controlled old name and verify cart and checkout return URLs. Revert to the previous healthy mapping on failure. Track both registrations until explicitly retired. Disconnecting a route must never cancel registration or renewal.

**Pass.** Reject foreign claims, duplicate races, stale tokens, bad DNS and unauthorized disconnects. Verify canonical HTTPS redirects without loops, correct store content and canonical metadata. Simulate failed renewal and expiry. Disable unsafe custom routing and keep the preview independently reachable without redirecting to a broken host. Authorized disconnect removes routing and canonical binding without SSH. Require fresh proof on reassignment.

### 3. Catch renewals before the charge

Sync registrar records daily and after provider events. Store expiration, auto-renew status, next expected debit, last safe change date, current renewal quote, last successful sync and confirmed paid-through date. Track certificate expiry separately. Use provider-specific deadlines. Flag missing dates or stale syncs for manual verification. For external domains without API access, record the responsible party and verified date with reminders, never assume OEM has renewed them.

Show an OEM renewal queue ordered by earliest action date. Send alerts 60, 30, 14 and 7 days before the earliest charge, change cutoff or expiry, with immediate escalation for failed payments, disabled renewal, stale data or over-cap quotes. Assign an operator and track acknowledgment through resolution. Use provider auto-renew only where the cap is enforceable. Otherwise schedule an early controlled renewal with manual fallback. For renewals above $20, request fresh business approval and collect only the difference before renewal. Apply the same premium permission, price checks and payment recovery rules as registration. On refusal or no response, alert both parties early enough to arrange a transfer or switch while the existing site stays live. Never silently overspend or let a blocked renewal disappear from the queue.

**Pass.** Advance the fake clock across an early debit, price increase, missed sync, declined payment, duplicate event and successful recovery. Confirm alerts reach the correct owner once per threshold, no double charge occurs and renewal closes only after registrar confirmation and an advanced expiry. Verify registration and TLS failures independently.

### 4. Transfer management to the business

Exercise an authenticated owner request to transfer the domain to a registrar of the business’s choice. Verify authority, provide transfer credentials securely and track the handoff until the provider confirms completion. Keep renewal monitoring active while pending. Confirm the new renewal responsibility and end OEM renewal spending after transfer. Retain audit evidence without transfer secrets.

**Pass.** Reject cross-business requests. A delayed or failed transfer stays visible with its renewal deadline. Successful transfer preserves business ownership and grants no access to OEM source code, repositories or deployment credentials.

**Evidence and disable.** Save redacted quotes, ledger, alert history, audit actor, routing assertions, TLS outcomes and unaffected Birch checks. Pause new purchases, keep renewal monitoring active and assign pending renewals to an operator before disabling automation. Restore the last healthy route or preview. Real registrar pricing, deadlines, transfers, DNS and certificate lifecycle remain release gates.

## TB-06.5 — Recover a release and patch one starter

**Build.** Establish two healthy releases per store. Fail Cedar’s candidate build, then separately inject a post-promotion health failure. Exercise one-click restoration of the last healthy digest and compatible config without rebuilding. Repeat with Birch while Cedar stays fixed.

**Pass.** A failed build never becomes active. A failed health check can be reversed by an authorized operator. Reject foreign releases and unauthorized rollback. Verify routes, checkout handoff, data and untouched store hashes after each recovery. Patch a synthetic vulnerable dependency in an opted-in store via a reviewed starter upgrade. Preserve custom edits, prove the regression is fixed and leave unrelated stores unchanged. Track affected versions and require controlled remediation of critical issues even when routine upgrades are deferred.

**Evidence and disable.** Record before/after versions, checks, recovery time and release audit. Pause promotion or upgrade rollout on failure. Use a known-safe release or maintenance if rollback would restore a critical vulnerability.

## Completion and release review

- For each tracer attach touched files, reviewable commit, exact commands, expected and observed results, focused unit, integration, contract and browser tests as applicable, structured logs with correlation IDs, residual risks and exercised rollback. Deterministic failures block release regardless of AI evaluation.
- For every private action verify server-side membership and capability plus forced PostgreSQL RLS under the runtime role. Test A↔B, missing context and pooled connection reuse. Keep handlers thin, rules in services and SQL in repositories. Use additive migrations. Update OpenAPI and regenerate TypeScript and Swift together for contract changes.
- Require operator review for shared backend, auth, payments, database and real release changes. Before pilot, validate Firebase Hosting quotas and deployment throughput for 100 stores, measured cost against approved limits, private repo controls, actual independent deployments and reverts, domain ownership, TLS renewal and recovery. Keep source proprietary on offboarding.
- PRD 09 must repeat failover in staging with alerts, a recovery runbook and scheduled readiness checks. Local passes do not establish production isolation, availability or CI/CD correctness.
