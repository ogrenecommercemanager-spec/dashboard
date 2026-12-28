# PRD 04 · Start Wave B with Stripe Connect

> **Historical kickoff only.** The original sequence below was superseded by the [14-tracer plan](prd-04-plan.md). Use the [closeout](prd-04-closeout.md) and [PRD 05 handoff](prd-05-handoff.md) for current work.

## Original kickoff prompt

> Resume OEM after PRD 03. Check the merge and CI status of codex/tb031 against origin/main and preserve all existing worktrees. Read AGENTS.md, README.md, docs/architecture, docs/decisions, the PRD 03 closeout and this handoff. Read the original Wave B roadmap and PRDs 04 and 05 together. Propose a coordinated tracer plan, then work on TB-04.1 only using synthetic businesses and Stripe sandbox data. Demonstrate readiness changing through a verified event and default denial for an unready business. Report actual evidence and stop on a failing acceptance test. Keep live payments and production changes out of scope.

## Find the right baseline

1. Run `git worktree list`, `git status --short --branch` and `git fetch origin main`. The original Desktop checkout contains other work. The Wave A review branch is `codex/tb031` in `~/.codex/worktrees/tb031/OEM`. Its final acceptance commit is `42b54f4`. Documentation follows it.
2. Confirm the PR is merged and the closeout exists on main. Account for squash merges. If review is pending, plan from the review head and keep new implementation outside that PR. After merge, use a fresh codex branch and isolated worktree from current origin/main.
3. On Andrew’s Mac open `~/Desktop/website_platform_all_14_prds/PRDs/`. Read `00_README_implementation_order.md`, `PRD_04_stripe_checkout.md`, `PRD_05_catalog_orders.md` and the adjacent Foundations directory one level up.
4. Recreate the [local owner stack](tb-03-1.md) with fresh disposable data, current migrations and runtime grants. Check ports before reuse. The prior dashboard, API and Auth emulator used 15131, 18031 and 19099. Temporary environments can disappear. SQLx tests require a separate disposable cluster.
5. Run `python3 -B packages/contracts/check_policy.py` and the [two-business smoke test](tb-03-9.md). Confirm the baseline before extending it.

## What exists

The [commerce API](prd-02-closeout.md) snapshots server prices and quantities into retry-safe drafts. The [access matrix](prd-03-closeout.md) covers staff and owners. Draft creation gives no payment authority. No Stripe account mapping, verified payment state or inventory reservation is established by this flow.

Keep routing thin, business logic in services and SQL in repositories. Review api/src/team/policy-v1.json and packages/contracts/check_policy.py together. Update packages/contracts/openapi.json and regenerate TypeScript and Swift clients when adding operations. Preserve [request tracing](tb-03-8.md) through every new failure path.

## TB-04.1 · One fake merchant reaches readiness

- Before integration, check current Stripe documentation and sandbox availability. Record the proposed connected-account and charge model, merchant responsibilities, fees, losses and refund handling. Resolve fee compatibility before taking payments. Keep credentials in local secret configuration.
- Propose owner-only onboarding and explicitly decide who can read status. Test both staff roles. Bind each provider account to one verified business and enforce membership plus row-level security on merchant calls.
- Connect a dashboard action to POST /v1/stripe/onboarding-link and GET /v1/stripe/status. Persist the mapping and readiness state. Show pending, ready and restricted states with a next action. Returning from onboarding only triggers a refresh.
- For POST /v1/payments/webhooks, verify the signature over raw bytes before parsing, deduplicate event IDs and resolve the business from the stored mapping. Reconcile stale events against provider state. Exclude onboarding URLs, secrets and raw payloads from logs.
- Exercise two businesses. Verify denied access, invalid signature, duplicate delivery, unknown mapping, interrupted onboarding and readiness loss. Prove checkout eligibility defaults to denied and follows verified status. Repeat against the actual sandbox before calling the tracer complete. Record any missing provider setup separately from simulated results.
- Save redacted request IDs, state transitions, command results and rollback steps. If the gate fails, disable new onboarding and checkout, preserve event records and reconcile pending deliveries before retrying.

## Coordinate with PRD 05

Suggested sequence, one working tracer at a time. The original PRDs each list five starting slices. Revisit the split after the first demo.

| Sequence | Demonstration |
| --- | --- |
| 04.1 | Connect sandbox readiness using an existing fake business |
| 05.1–05.3 | List one purchasable SKU, edit inventory and turn a cart into a server-priced draft |
| 04.2–04.3 | Complete one test checkout, then replay duplicate and out-of-order events with one ledger effect |
| 05.4 | Connect verified payment to fulfillment and stock changes |
| 04.4–04.5 | Exercise authorized refunds, application fees, disputes, failed payouts and reconciliation |
| 05.5 | Test competing buyers, reservation expiry and recovery without overselling |
| 06 | Deploy independent storefronts, connect domains and rehearse rollback and critical upgrades |

Before 04.2 agree on money units, tax, shipping, discounts, stock reservation expiry, order states and retry keys. Before 06.1 review [API discovery and failover](prd-06-api-failover.md). Provider choice, backup routing and recovery evidence are still open.
