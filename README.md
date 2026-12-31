# OEM platform

[PRD 06 results](docs/prd-06-closeout.md) · [Review and reproduce](docs/prd-06-handoff.md) · [PRD 07 handoff](docs/prd-07-handoff.md)

[PRD 03 closeout](docs/prd-03-closeout.md) · [PRD 04 closeout](docs/prd-04-closeout.md) · [PRD 05 handoff](docs/prd-05-handoff.md) · [Slack operations](docs/slack-agent-plan.md) ·
[Wave A walkthrough and local acceptance results](docs/tb-03-9.md)

The local dashboard reads a synthetic product through Axum and PostgreSQL. On a fresh volume, Store A has Cedar Candle and Store B starts empty. Select a store to add a product or click a product name to edit it. Both buttons use public test credentials. Only run this on a trusted local machine.

Compose runs migrations and fixture setup before starting the API as platform_runtime. See [write checks and rollback](docs/tb-02-2.md).

## Engineering records

- [PRD 07 — Self-service onboarding closeout and remaining release gates](docs/prd-07-closeout.md)
- [PRD 08 — Merchant interfaces handoff](docs/prd-08-handoff.md)

- [TB-03.8 API health, incident drill and request lookup](docs/tb-03-8.md)
- [TB-03.7 route permissions and tenant isolation](docs/tb-03-7.md)
- [TB-03.6 ownership transfer and account closure](docs/tb-03-6.md)
- [TB-03.5 iOS catalog parity](docs/tb-03-5.md)
- [TB-03.4 delegated description drafts](docs/tb-03-4.md)
- [TB-03.3 staff role changes and immediate removal](docs/tb-03-3.md)

- [TB-03.2 staff invitations, permissions and test instructions](docs/tb-03-2.md)

- [TB-03.1 local owner sign-in and business creation](docs/tb-03-1.md)
- [PRD 03 implementation plan](docs/prd-03-plan.md)

- [PRD 02 closeout and verification](docs/prd-02-closeout.md)
- [How OEM works after PRDs 1 and 2](docs/prd-01-02-guide.md)
- [PRD 03 handoff](docs/prd-03-handoff.md)
- [PRD 05 closeout](docs/prd-05-closeout.md) · [Tabled catalog work](docs/prd-05-tabled-items.md) · [PRD 06 handoff](docs/prd-06-handoff.md)

## API development and storefront routing

- [API maintenance standard](docs/architecture/api.md) maps operations to files and covers naming, inputs, outputs, updates and retirement.
- [Storefront API discovery decision](docs/decisions/ADR-0002-storefront-api-routing.md) and [PRD 06 acceptance plan](docs/prd-06-api-failover.md) define the required automatic backup behavior. Implementation is pending.

## Prerequisites
- Docker Desktop or Docker Engine with Compose v2
- Git

## Run
```bash
docker compose up --build
```
Open http://localhost:5173 and click **Create and load demo business**. The API is at http://localhost:8080/healthz.

## Verify
```bash
curl -fsS http://localhost:8080/healthz
curl -fsS -X POST http://localhost:8080/v1/dev/seed-business
```
The button issues POST followed by GET through the Vite proxy; the resulting name comes from PostgreSQL. Docker Compose provisions only local test services. To reset the local database: `docker compose down -v` (destructive to local demo data).

## What this does *not* establish
- These local checks do not establish Firebase identity, production isolation, auditability or production readiness.
- Local dev endpoints are explicitly disabled outside `APP_ENV=local`. Never publish these endpoints to the internet.
- The catalog endpoint is available only with APP_ENV=local.

See [docs/architecture](docs/architecture) and [AGENTS.md](AGENTS.md).

## Local draft orders

In Store A choose Cedar Candle and a quantity under Draft order. The fixture uses USD 18.00 per candle. Only priced products can be ordered. New products start unpriced. See [order checks, scope and rollback](docs/tb-02-4.md).

## Migration compatibility and PRD 02 status

Run `python3 scripts/check_migration.py` from a checkout containing both revisions. It builds the previous and current API images and uses a disposable PostgreSQL container. See [rollout evidence](docs/tb-02-5.md) and [remaining PRD 02 work](docs/prd-02-review.md).

## Merchant interfaces

See the [PRD 08 closeout](docs/prd-08-closeout.md), [review instructions](docs/prd-08-handoff.md) and [PRD 09 handoff](docs/prd-09-handoff.md).
