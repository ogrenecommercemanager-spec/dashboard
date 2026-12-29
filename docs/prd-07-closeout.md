# PRD 07 — Self-service onboarding closeout

**Local engineering closed on December 29, 2026. Production release remains blocked.** The owner deferred the unassisted human walkthrough. All five [planned tracers](prd-07-plan.md) passed their local exercises. The 81-second result is automated test time. It gives no measure of merchant usability.

The implementation is on codex/tb071, based on dashboard b1202cd with storefront-starter 3e0c59a. These are the matching PRD 06 review revisions. Shared backend, identity, payment and database changes still require operator review before merge.

## What passed

| Tracer | Evidence |
| --- | --- |
| [07.1 — Verified owner and resume](tb-07-1.md) | One business, membership and session after a lost response. Fresh sessions restored progress. |
| [07.2 — Catalog review](tb-07-2.md) | The approved fixture produced a mock draft. Only an approved edit appeared in the storefront. Quota and rejection checks passed. |
| [07.3 — Private preview](tb-07-3.md) | One local repository and one active preview after a failed build and a lost acknowledgement. |
| [07.4 — Launch checklist](tb-07-4.md) | Simulated TLS expiry and signed test account restrictions blocked stale actions. Ordinary checkout remains disabled for guided stores. |
| [07.5 — Automated pilot rehearsal](tb-07-5.md) | Chromium and the iPhone simulator agreed on draft and final state. Two deliveries produced one simulated $23.50 receipt. The financial ledger remained empty. |

The final run passed 25 Rust library tests and 11 standard tenant tests. Six opt-in drills were excluded from the standard suite. The managed-domain drill passed separately. OpenAPI validation, policy review, generated client comparison, Swift type checking and dashboard build passed. The reports link the results to reproduction commands, files, risks and disable steps.

## Reopen these gates before release

- **Pilot and payments.** Use the [human walkthrough record](tb-07-5-pilot.md) when the owner resumes testing. Record time, friction, assistance, an authenticated buyer order and a reconciled sandbox payment. Verify an authorized support operator can identify the blocker. The current support evidence covers an owner-exported summary.
- **Identity, uploads and AI.** Validate real sign-up and email delivery. Keep general product and brand uploads disabled until type, size, decode, malware and isolation checks pass. The only accepted image is the reviewed candle fixture. The mock uses bounded units. Validate provider costs, model quality, disallowed claims, tool restrictions and abandoned-job recovery before enabling live generation.
- **Provisioning and domains.** Carry forward the [PRD 06 release gates](prd-06-closeout.md), including repository privacy, durable recovery after restart, hosted isolation, registrar reconciliation, DNS and certificate lifecycle. Resolve trial, cancellation and overlapping domain coverage before charging. No automatic domain purchases or releases.
- **Review and rollout.** Require an operator-reviewed PR and environment-specific validation. Keep deferred commerce work paused. No production credentials, privileges, merchant data, provider spending or deployment were needed for these tests.

## Disable and audit

Stop the local adapter and unset VITE_ONBOARDING, VITE_PILOT and OEM_DEMO_PREVIEW_SESSION. Keep the payment block in place. Restore compatible prior application builds together if needed. Retain all five additive migrations and stored evidence. Do not delete tenant records or reverse migrations automatically.

Closeout changed this report, the plan status, the starting brief and the README index. The separate Desktop plan points to this record. Verification included comparing all 50 pre-closeout files with the tested snapshot, reviewing the saved regression and rehearsal logs, checking local document links and running git diff --check. No application behavior changed during closeout.

## Review and handoff

Continue with the [PRD 08 handoff](prd-08-handoff.md). The dashboard review includes prerequisite b1202cd because main ended at e2dbfd2. Review the separate local storefront-starter revision 3e0c59a before merging. It was unpublished at handoff. Follow the [paired checkout instructions](prd-06-handoff.md).

Use VITE_ONBOARDING for the guided lab and enable VITE_PILOT only for the rehearsal. The onboarding simulator targets port 18074. Ordinary merchant mode uses 18031. Mock generation units represent no provider charges.

The review update indexes the handoff in README.md, maps seven operations in docs/architecture/api.md and corrects the starter reference in docs/prd-06-handoff.md. api/Dockerfile now copies the embedded candle fixture. packages/contracts/check_live.py checks missing owner routes and unavailable providers in the disposable fixture. Enabled paths still need the tracer labs.

From api, cargo fmt --all -- --check and cargo clippy --all-targets --locked --offline -- -D warnings passed. From the repository root, python3 packages/contracts/check_policy.py reviewed 56 API operations and four infrastructure/demo operations. With migrated PostgreSQL 17, runtime, fixtures and contract_device SQL and a loopback fixture router, python3 packages/contracts/check_live.py --disposable-port 18078 verified 90 responses and 41 documented operation/status pairs. The release image still needs CI verification. If packaging fails, retain the prior image and investigate the build context. Revert documentation and test changes independently if needed.
