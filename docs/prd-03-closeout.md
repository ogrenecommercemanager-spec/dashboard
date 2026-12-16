# PRD 03 · Authentication, tenancy and permissions

**December 16, 2026 · All nine local tracers passed.** The [original handoff](prd-03-handoff.md) and [plan](prd-03-plan.md) describe the starting point. Use the [owner walkthrough](tb-03-9.md) to review this branch and the [PRD 04 handoff](prd-04-handoff.md) to resume.

## Review by capability

Each linked record includes the local setup or prerequisite, checks and recovery guidance. The first five follow the source PRD. The last four cover ownership, isolation, diagnostics and cross-client acceptance.

| Tracer | What to verify | Important boundary |
| --- | --- | --- |
| [1 · Sign-in](tb-03-1.md) | Create a business with its first owner and switch between memberships | Firebase emulator supplies identity. The API resolves access from current database records |
| [2 · Invitations](tb-03-2.md) | Invite an Admin or Employee and accept with the verified address | Self-invitation and reuse are blocked. The local code is shared manually |
| [3 · Revocation](tb-03-3.md) | Remove someone while their editor is open and attempt to save | The next protected operation checks membership even with an existing login |
| [4 · Delegation](tb-03-4.md) | Save a description draft, pause, resume and revoke | One product, three saves in 15 minutes, deterministic template, zero model spend |
| [5 · SwiftUI](tb-03-5.md) | Compare catalog editing and denial with the web client | Simulator coverage is limited to the companion flow |
| [6 · Ownership](tb-03-6.md) | Transfer designation and check access before closing an account | New businesses require an active designated owner at commit. Previous owners retain co-owner rights after transfer |
| [7 · Route policy](tb-03-7.md) | Review 21 operations plus four infrastructure/demo operations | Exercise foreign reads and writes, ambiguous scope and reused database connections |
| [8 · Diagnostics](tb-03-8.md) | Trace a rejected request, inspect timing and rehearse recovery | Operator data stays separate from business activity |
| [9 · Acceptance](tb-03-9.md) | Switch from owner to Employee across two catalogs with the same slug and back | Check products, draft visibility and controls in both directions |

## Access decisions to preserve

| Action | Employee | Admin | Owner |
| --- | --- | --- | --- |
| Edit product details | Yes | Yes | Yes |
| Set a price or delegate a task | No | No | Yes |
| Create an order draft | No | Yes | Yes |
| Invite or remove Employees | No | Yes | Yes |
| Invite Admins or change staff roles | No | No | Yes |
| Appoint co-owners or transfer ownership | No | No | Primary only |

Admin and Employee are the two staff roles. Ownership is a separate responsibility. A business ID selects a scope. The server checks the actor, active membership and capability, and PostgreSQL row-level security restricts tenant data. Keep both checks. Self-service identity operations and limited agent credentials have distinct rules in the [route matrix](tb-03-7.md). No payment operation is authorized by this table.

## Evidence and remaining review

The [final local run](tb-03-9.md) recorded 24 backend tests, 399 live response checks, 12 browser tests, four collector tests and five simulator scenarios. The counts measure different things. The drill restored a second disposable database and reported 114 events with zero dropped or invalid.

For privileged changes, correlate actor, business and request ID with the durable audit outcome. A permission check alone cannot prove a write committed. Review [audit failures and operator recovery](tb-03-8.md) before changing logging. Keep personal data, credentials and private snapshots out of PR evidence.

Before release, review the actual PR checks, migration order and runtime grants. Validate deployed identity verification, invitation delivery, account lifecycle, audit coverage and retention, operator access and independent alert delivery. Rehearse recovery in the target environment. Production isolation, merchant readiness and payment processing remain unverified.

## Safe stop

Stop the owner UI and API together if access checks fail. Preserve schema history and audit records. Use the impacted tracer’s disable steps and a compatible reviewed build. Keep fixture credentials confined to disposable demos. For diagnostics alone, stop the collector and restart without OEM_DIAGNOSTICS_SOCKET.

The Markdown follow-up adds this record and the handoff, updates README.md and corrects two links in tb-03-9.md. Check relative links and run git diff --cached --check. Reverting the documentation commit only removes those edits.
