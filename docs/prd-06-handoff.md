# PRD 06 · Storefront starter, domains and independent deployments

## Start a new conversation

> Resume OEM in /Users/andrewogren/.codex/worktrees/tb041/OEM. Read AGENTS.md, README.md, docs/architecture/, docs/decisions/, docs/prd-05-closeout.md, docs/prd-06-handoff.md and docs/prd-06-api-failover.md. Read Andrew's original PRD 06 and implementation order referenced below. Check worktrees, branch, local changes and PR merge status. Preserve existing work. First propose the local routing decision and TB-06.1 acceptance plan for review. Use synthetic data, keep the tabled PRD 5 work paused and avoid paid infrastructure, deployments, account changes and external messaging. Work one tracer at a time and stop on failed acceptance.

On Andrew's Mac, read these files under ~/Desktop/website_platform_all_14_prds/PRDs/.

- 00_README_implementation_order.md
- PRD_06_storefront_deployments.md

## Baseline and boundaries

Run `git worktree list`, `git status -sb` and `git log -12 --oneline`. The PRD 5 branch is codex/tb058. Verify [the closeout](prd-05-closeout.md) and the generated public client are present before branching from updated main after merge. The separate Desktop checkout contains earlier records. Preserve it. See [the earlier storefront record](prd-01-02-guide.md) before assuming private provisioning or custom domains work.

Keep [PRD 5 follow-ups](prd-05-tabled-items.md) paused until Andrew revisits budget after starting work. Use local assets, existing PostgreSQL and disposable processes. No S3 bucket, second database, domain purchase or recurring services are needed for the first proof. Paid services, real repositories for merchants, DNS, TLS and deployment changes need separate review.

[ADR 0001](decisions/ADR-0001-repository-strategy.md) separates the shared platform, versioned starter and private merchant storefronts. [ADR 0002](decisions/ADR-0002-storefront-api-routing.md) requires one stable HTTPS API origin per environment. Merchant code receives public configuration only. Build untrusted frontend changes without backend credentials or deployment privileges.

## Before 06.1 — agree on routing

Proposed local exercise for review: use a local HTTPS reverse proxy in front of two compatible Rust API processes sharing one disposable PostgreSQL database. Route only to the expected environment and compatible ready builds. Document probe cadence, timeout and recovery targets, unhealthy and recovery thresholds, failback, estimated cost and a manual pin or maintenance switch before implementation. This tests process loss. The host, database and proxy remain shared failure points. Production topology and provider remain open.

## First tracer — two storefronts

1. Run the PRD 5 baseline from api with a disposable test DATABASE_URL, dashboard dependencies, browser and contract tools available. Use `OEM_TEST_BROWSER=1 cargo test --locked --offline --test tenant_isolation public_sku -- --nocapture`. Inspect [the test](../api/tests/tenant_isolation/storefront.rs), [local projections](../api/local/runtime.sql) and [contract](../packages/contracts/openapi.json).
2. Build two local instances from one React, TypeScript and Vite starter. Use distinct public titles, aliases and fixture SKUs for cedar and birch. Resolve PUBLIC_API_BASE_URL through the shared client. Check whether its relative URL handling needs an adapter. Keep shared changes in the generator and regenerate both clients. Never use a merchant token or an authenticated catalog endpoint for browsing.
3. Use GET /v1/storefront/product?store=...&sku=... for one published item per store. This is a single-SKU lookup. A public alias selects published content and grants no private access. Test missing, unpublished and mismatched pairs, swapped config, cached navigation, and absence of cross-store assets or private fields.
4. Verify separate browser titles, product names, USD prices, availability, mobile layout, keyboard access and safe outage states. Scan bundles for secrets and inspect CSP. Record commands, request IDs, screenshots and artifact hashes. Disable the local starter and proxy for rollback. Leave catalog and order data intact.

## Sequence after 06.1

| Checkpoint | Acceptance evidence |
| --- | --- |
| 06.1a | Pass the [full failover drill](prd-06-api-failover.md) before provisioning. Measure failover and controlled return. Preserve carts, exclude incompatible backups and prove one committed order after a lost response using the same key. |
| 06.2 | Generate a private test storefront through the admin flow. Verify tenant, repository, starter version, nonsecret config, isolated preview and repeat-run behavior. |
| 06.3 | Change only Store A's header. Record release checks, commit, artifact and URLs. Verify Store B routes and hashes remain unchanged. Require review before any real release. |
| 06.4 | Prove domain ownership before activation, reject foreign claims, check TLS and canonical routing, and test authorized disconnection with preview fallback. |
| 06.5 | Fail a candidate build or health check, restore the last healthy release, then validate a targeted critical starter upgrade without changing unrelated stores. |

Before pilot activation validate hosting quotas and deployment throughput for 100 stores, certificate lifecycle, operating costs and recovery. PRD 07 consumes provisioning and PRD 09 needs staging failover evidence. Keep production readiness separate from local tracer results.
