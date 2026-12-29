# PRD 06 addendum — Healthy API routing for every storefront

This repository addendum supplements the original storefront PRD. Follow [ADR 0002](decisions/ADR-0002-storefront-api-routing.md). The [local drill](tb-06-1a.md) passed. Staging remains open. The existing dashboard proxy, readiness checks and frontend release rollback do not demonstrate API failover.

## Sequence

- **Before TB-06.1** — Platform engineering selects a routing approach and documents primary and backup failure domains, cost, health thresholds, timeout budget, maximum recovery time and the rollback switch. Begin with disposable local services. Keep cloud resources subject to operator review.
- **TB-06.1** — The shared starter uses PUBLIC_API_BASE_URL and a public store identifier. Verify two synthetic stores with different published products. The current local merchant product endpoint is unsuitable for public storefronts.
- **TB-06.1a, new checkpoint before TB-06.2** — Run the acceptance exercise below on two compatible API instances behind one stable test address. Pass this before automating store generation. Preserve the original PRD's numbering.
- **TB-06.2 and PRD 07** — Automate environment configuration in the starter and provisioning flow. Storefront repositories receive a versioned public client and stable origin. No origin-specific routing code or backend credentials belong in generated stores.
- **PRD 09, before production activation** — Confirm the same behavior in staging using the selected infrastructure. Add alerts, a recovery runbook and a scheduled review of fallback readiness. Document remaining shared dependencies.

## TB-06.1a acceptance exercise

Use two synthetic stores, a primary and backup and the same authoritative test database. Record the storefront artifact hashes before and after. Keep an active browser session open through the switch.

| Exercise | Required observation |
| --- | --- |
| Healthy primary | Both stores load only their own published records through the same origin. The backup is eligible. |
| Primary unavailable or unready while still live | New reads go to the backup within the agreed time budget. No frontend rebuild, DNS edit, hardcoded host change or manual refresh is required. |
| Invalid tenant or permission | Requests remain denied on both paths. The router never retries a denial as a server failure. |
| Lost order response after commit | Recover the original result using the same key against the backup. Verify one order, one logical set of lines and one outbox event. Use a synthetic authorized order client until public checkout exists. |
| Both unavailable or shared data unavailable | Browsing shows the outage state. Cart contents survive. No checkout, payment or invented success. Recovery does not auto-submit a pending order. |
| Flapping primary and controlled return | The router keeps using the healthy backup until recovery criteria pass. Verify no routing loop, duplicate writes or tenant leaks. |
| Wrong environment or incompatible backup | Exclude the candidate. Do not forward credentials or business data to it. |
| Operator rollback | Pin the verified destination or enter maintenance mode. Both frontend hashes and the stable public address remain unchanged. |

Attach commands, observed outage and recovery times, destination and release evidence, request IDs, tenant assertions, database counts and rollback results. Repeat the lost-response exercise for payments against a sandbox when PRD 04 supplies that workflow. Record failures before advancing. An untested backup is an open release risk.
