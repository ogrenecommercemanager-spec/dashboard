# PRD 03 · Wave A working plan

Work in order on disposable accounts and databases. Each tracer ships a visible workflow with positive and negative tests. Stop on failure, add a regression test and fix it before advancing. Record files, commands, results, risks, disable steps and operator review for shared changes. Keep OpenAPI, Swift and TypeScript synchronized. Retain compatible schema on rollback. Never restore access by falling back to demo identities.

## 03.1 · Sign in and open a business

Start with an empty account, show Create business explicitly so future invitees can join without creating stores. Verify Firebase identity in Rust before selecting a business. GET /v1/me and GET /v1/businesses require only identity. POST /v1/businesses takes a name and retry key. Assign ownership server-side. Commit business, membership and audit together. Keep local fixtures isolated. Resolve provider plus subject throughout SQL and policy. Restrict runtime grants and force transaction-local row security.

Show a real business name, loading, empty, failure and sign-out states. Clear account-specific caches and pending requests on switch. Test A and B in separate sessions, foreign selection, expired/invalid credentials, provider collisions, repeat login, retry, rollback and pooled connections. Start recording safe request IDs, error codes, route timings and audit links here.

## 03.2 · Invite team members

Only Admin and Employee are assignable. Ownership stays protected. Proposed defaults pending review: Employee can read and edit catalog content. Admin can also manage orders and invite or revoke Employees. Reserve ownership, Admin appointments, financial settings, deployments and delegation for owners. Deny unlisted actions. Share versioned fixtures across clients and API for all PRD capability areas.

Show pending and accepted invites. Accept once with the intended verified account. Reject expired, reused, wrong-recipient and self-promotion attempts. Prove a product edit succeeds and payment settings are denied by policy. Record missing downstream endpoints for integration tests when introduced.

## 03.3 · Change or revoke access

Use PATCH and DELETE on memberships. Keep an employee editor open while the owner downgrades or removes them. The next request must enforce current membership even with a valid token. Check no write occurred, stale UI clears, other businesses remain usable and the change is audited.

## 03.4 · Delegate one task

Grant one business a time-limited description draft action. Show scope, expiry, activity and revoke controls. Use a deterministic agent to save a draft. Check price changes, refunds, foreign access, prompt-driven escalation, expired and revoked grants are denied. Exercise an independent pause control and cost limits.

## 03.5 · Repeat on iOS

Minimal SwiftUI sign-in, business selection and product edit via generated Swift client. Compare identical owner, Admin, Employee, expired and revoked cases against the web and API policy results. Capture simulator evidence.

## 03.6 · Protect ownership and history

Exercise second owner, transfer, concurrent last-owner removal and demotion, account removal and multi-business switching. Preserve required orders without continued access. Verify impersonation defaults off and any emergency path expires and is audited.

## 03.7 · Check every sensitive route

Inventory methods against the role matrix. Fail on missing policy coverage. Exercise allowed and denied calls with swapped resources across A/B, stale sessions, agent scopes, pooled connections and direct SQL under restricted runtime grants. Repeat PRD 02 regression and migration compatibility checks.

## 03.8 · Diagnose incidents and measure performance

Build instrumentation with each earlier workflow. This checkpoint proves an operator can answer what failed, when it started, who was affected, how slow it was and what changed.

- Give users a copyable request ID on errors. Join it to structured events with UTC time, environment, release, route template, method, status, safe code, duration and outcome. Trace auth, policy, pool wait, database and external call times separately. Preserve retry correlation and distinct attempt IDs.
- Keep privileged audit history separate and access-controlled. Record actor, delegator where relevant, tenant, action, target reference, outcome and request ID. Verify failed writes cannot leave misleading success records. Capture denials without trusting supplied tenant IDs.
- Provide an operator view with time and release filters, traffic, error rates, p50/p95/p99, slow routes and pool pressure. Group errors by route and code. Keep identifiers out of metric labels. Restrict detailed lookup. Exclude tokens, invite links, email, raw URLs, bodies and SQL parameters. Test redaction with canaries.
- Run repeatable synthetic workloads, document sample size, concurrency, latency budgets and instrumentation overhead. Inject slow queries, pool exhaustion, expired credentials and a server error. Distinguish expected denials from outages. Set alert thresholds from measured baselines, test deduplication and recovery through a local sink.
- Pass when a reviewer can follow a UI error to the failing stage and release, identify the slowest dependency, verify affected scope and confirm recovery. Record time to diagnose. Test audit access boundaries, retention, telemetry failure, cost controls, rollback and isolated restore. List unverified cloud alerts and recovery objectives separately.

## 03.9 · Put the whole foundation in the owner's hands

Polish the actual dashboard with consistent navigation, business switcher, catalog and draft orders, Team, Agent access and scoped Activity. Keep platform diagnostics restricted. Include responsive layouts, keyboard navigation, confirmations, useful empty states and actionable errors. Provide disposable demo data and a guided checklist with expected outcomes.

Owner walkthrough: sign in, create a store, edit a product, start a draft, invite an Employee in another browser, revoke mid-edit, try Admin permissions, run and revoke a draft grant, inspect activity and copy an error reference. Include a second store, ownership transfer on disposable data and a companion iOS check. No database commands required for the reviewer.

Independently run browser, simulator, API, RLS, contract, performance and recovery suites. Attach evidence and a reset guide. Reconcile PRD 01 deferred items, PRD 02 regressions and PRD 09 controls before reporting Wave A status. Separate local evidence from production approvals.
