# PRD 02 closeout · TB-02.9

December 15, 2026 · Branch `codex/tb021` · Base `abdd2c2` · API revision `f87f0b5`

**Engineering result:** All five original local tracers and three follow-up checks passed. Ready for operator review of the local Rust and PostgreSQL foundation. Use the GitHub PR for the current checks, approval and merge status. Shipping to production is a separate decision.

[Owner walkthrough](prd-01-02-guide.md) · [Engineering review](prd-02-review.md) · [PRD 03 handoff](prd-03-handoff.md) · [API standard](architecture/api.md)

## Evidence by change

| Work | Commit | Demonstrated |
| --- | --- | --- |
| [02.1](tb-02-1.md) | b884d70 | One seeded product reaches the correct dashboard through a restricted login. |
| [02.2](tb-02-2.md) | b323b57 | Create and edit products with audit rollback and per-business slug uniqueness. |
| [02.3](tb-02-3.md) | 25bf4ad | Cross-business requests fail at HTTP and direct SQL boundaries. |
| [02.4](tb-02-4.md) | 71d690e | Draft, immutable lines and outbox event commit together. Duplicate requests recover the draft. |
| [02.5](tb-02-5.md) | 96b106d | Old and new builds share the expanded database. Restart and re-upgrade preserve records. |
| [02.6](tb-02-6.md) | 25a7ada | Four explicit and 48 generated price and quantity cases. |
| [02.7](tb-02-7.md) | 60259dc | Runtime grants and row policies checked on eight tables, including revoked access. |
| [02.8](tb-02-8.md) | f87f0b5 | Pagination, contract checks, generated clients and correlated errors. |
| [Routing decision](decisions/ADR-0002-storefront-api-routing.md) | d638fec | Owner requires stable storefront API routing with backup. Implementation belongs to [PRD 06](prd-06-api-failover.md). |

## Final local verification

Use disposable PostgreSQL 17 and synthetic identities only. Setup is in [02.1](tb-02-1.md). The Rust tests provision a cluster-wide role. Use a separate SQLx cluster from the Compose stack.

- In api, ran `cargo fmt --all -- --check`, `cargo clippy --locked --all-targets -- -D warnings` and `cargo test --locked --all-targets`. All 14 integration tests passed.
- Ran `python3 packages/contracts/generate.py` and compared both generated clients with Git. No drift. `swiftc -typecheck packages/contracts/Catalog.swift` passed. In apps/dashboard, `npx tsc --noEmit` and `npm run build` passed.
- Ran `docker compose -p oem029 up -d --build` with temporary loopback port overrides for API 18089 and dashboard 15179. From apps/dashboard ran `PLAYWRIGHT_BASE_URL=http://127.0.0.1:15179 npx playwright test`. Five Chromium tests passed.
- Ran `python3 packages/contracts/check_live.py --disposable-port 18089` with the dependencies in [02.8](tb-02-8.md). Verified 61 HTTP responses and 21 documented method/status pairs. The Rust suite separately forces database failures. Compared the walkthrough with information_schema.columns on the fresh stack. All 48 columns matched by table, name, type and nullability. Both order JSON examples validated against OpenAPI.
- Ran `python3 scripts/check_migration.py`. The pinned 25bf4ad to 71d690e schema transition passed with 35 successful sampled reads, six audit events, one draft, one line and one outbox event after restoration. This replays the last schema change. It does not measure production traffic or the later pagination rollout. Keep both Git revisions reachable for reproduction.
- Stopped the test cluster and brought down oem029. The developer stack runs separately. No cloud migration, new infrastructure or production rollout was performed.

## Scope for approval

Accept the local core with the following explicit follow-ups. These remain release dependencies wherever the relevant functionality is exposed.

| Dependency | Outstanding evidence or work |
| --- | --- |
| PRD 03 | Verified identity, secure owner creation, membership and role policies, invitations, revocation, delegation and mobile parity. Current synthetic credentials are public. |
| PRDs 04 and 05 | Refund schema, payment facade, order state transitions, variants, carts, discounts, totals, overflow and concurrent stock checks. Current drafts have no payment or inventory effect. |
| PRDs 06 and 07 | Public catalog access, storefront credential isolation, primary and backup routing exercise before automated provisioning, private hosting and domain evidence. |
| PRDs 09 and 10 | Recovery evidence, cost and deployment controls, job execution and event deduplication. Draft idempotency currently lives on orders. Generalize only with a defined second use case. |
| Operator review | Verify the PR checks and approve the shared changes. Recheck actual runtime and migration privileges, recovery, instance limits and budget controls before a deployment. PRD 1 evidence covers its earlier scope only. |

## Rollback and review notes

Before merging, close the draft to leave main unchanged. To disable the local stack, run `docker compose -p <project> down` with the correct project and preserve volumes. Keep schema history intact. For a full return to the PRD 1 demo, use a separate disposable database. Never run its unrestricted demo routes against upgraded data. Deploy compatible clients alongside pagination because old clients can silently stop at page one.

The PR diff and individual evidence pages list implementation files. This closeout adds this record, the owner guide and the handoff, and updates README, the engineering review and the database and local development guides. Reverting the closeout documentation commit has no database effect.
