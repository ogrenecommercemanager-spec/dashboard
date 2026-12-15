# PRD 03 handoff — Authentication, tenancy and employee permissions

## Start the next conversation here

> Continue OEM with TB-03.1 only. Read AGENTS.md, README.md, docs/architecture, docs/decisions, the PRD 02 closeout and the original PRD 03. Verify the reviewed PRD 02 baseline and preserve existing work. Build a test owner sign-in through Firebase, Rust verification, a business and owner membership, and the dashboard. Demonstrate that signed-out users are denied and each synthetic owner sees only their own business. Stop on a failed acceptance test. Keep all real merchant data, cloud deployments and production privilege changes out of this exercise.

## Establish the baseline

- Remote repository is [dashboard](https://github.com/ogrenecommercemanager-spec/dashboard). The original checkout is `~/Desktop/OEM`. It contains separate PRD 1 work. Do not clean, reset or overwrite it.
- PRD 02 worktree is `~/.codex/worktrees/tb021/OEM` on `codex/tb021`. The last API change is f87f0b5 and the routing decision is d638fec. Documentation and review fixes can follow. Check the actual PR head, checks and merge status. Do not assume the PR is merged.
- Run `git status --short --branch`, `git worktree list` and `git fetch origin main`. Use an isolated PRD 3 branch from verified merged main. If review is pending, report that dependency and plan against the actual PR head. Keep PRD 3 implementation out of the PRD 2 review.
- Source requirements on Andrew’s Mac are in `~/Desktop/website_platform_all_14_prds/PRDs/PRD_03_auth_tenancy_roles.md`. Read the adjacent PRD 02 and the architecture foundation. See [closeout](prd-02-closeout.md), [schema and request walkthrough](prd-01-02-guide.md), [API conventions](architecture/api.md) and [database rules](architecture/database.md).
- The existing local dashboard may occupy 5173 and API 8080. Use a fresh Compose project, distinct loopback ports and a separate disposable SQLx test database. SQLx tests provision a cluster-wide login. Never point them at staging or production.

## What is in place

One Rust Axum API, React dashboard, PostgreSQL 17, SQLx, OpenAPI and generated TypeScript and Swift clients. Five migrations define eight application tables. The catalog and draft order routes are registered only in local mode. The current local login strings are public test fixtures. There is no verified Firebase session, invitation flow or user onboarding endpoint yet.

| Read this first | What to address |
| --- | --- |
| [Router](../api/src/app.rs) and [identity extractor](../api/src/tenancy/mod.rs) | Replace the fixture assumption on the new path. Identity must be available before any business is selected. |
| [Tenant repository](../api/src/tenancy/repository.rs) and [migrations](../api/migrations) | The provider is hardcoded to local in SQL and policy. The current user policy filters by subject. Separate identical subjects from different providers. |
| [Local grants](../api/local/runtime.sql) and [security tests](../api/tests/tenant_isolation/permissions.rs) | Runtime cannot create users or memberships. Businesses only permit local demo rows. Add a narrowly authorized onboarding path and policies. Preserve restricted runtime, forced RLS and transactional scope. |
| [Catalog repository](../api/src/catalog/repository.rs) and [order repository](../api/src/orders/repository.rs) | Actor lookup also assumes local identity. The draft policy binds orders to their creator. Revisit deliberately when adding employee access. |
| [Contracts](../packages/contracts/openapi.json) and [generator](../packages/contracts/generate.py) | Current generator handles a limited subset and assumes a business header. Extend it for identity-only operations before adding those clients. |
| [Dashboard](../apps/dashboard/src/Catalog.tsx) | Replace synthetic store buttons in the authenticated path with verified memberships. Clear cached state and isolate pending draft recovery by principal and business when identities change. |

## TB-03.1 — Owner creates business

1. Use disposable identities and a local test environment. Verify current official Firebase integration guidance before choosing the verifier. Keep test-only providers isolated. No credentials in the repository, browser logs or diagnostics.
2. Define the identity-only contract for GET /v1/me and GET /v1/businesses. PRD 03 specifies the outcome but leaves the creation operation open. Decide whether an explicit authenticated create or first-login provisioning fits the product. Neither should require a pre-existing membership or accept a role chosen by the browser.
3. Verify identity on the server, then map the trusted provider and subject to one internal user. Persist the business and its owner membership atomically. Make retries safe. Record actor, tenant and request ID. The existing audit table only supports product events, so plan an additive extension for onboarding.
4. Use the membership list to render the correct business name. For scoped operations recheck active membership and capability on each request. Apply trusted transaction-local context and RLS. A token claim or client-supplied ID alone grants no permission.
5. Show the whole path with two synthetic owners. Verify missing, invalid and expired identities fail. Verify ownership isolation, rollback on failure, repeated sign-in without duplicate membership, pooled connection cleanup and denial of foreign business selection. Preserve the PRD 02 negative tests. Run Rust, contract, generated client and browser checks. Record results, files, risks and disable steps before moving on.

Later tracers cover employee invitation, immediate revocation, limited agent delegation and iOS parity in that order. The [PRD 6 failover requirement](prd-06-api-failover.md) remains scheduled separately. Do not provision a registry or deploy cloud resources for owner onboarding.
