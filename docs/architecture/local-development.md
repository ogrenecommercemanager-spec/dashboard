# Local development

## Startup
`docker compose up --build`, then visit http://localhost:5173. Services: db (private Compose network), api (localhost:8080), dashboard (localhost:5173). `db` must pass `pg_isready` before API start. The migrate job applies embedded SQLx migrations before the fixtures job grants the runtime role access and seeds local data.

## Manual acceptance checklist
1. Fresh checkout starts with Compose on a machine with Docker.
2. `curl -f http://localhost:8080/healthz` succeeds.
3. Clicking **Create and load demo business** shows `Demo Candle Shop` and a UUID.
4. `docker compose logs api` shows no migration or SQL errors.
5. Stopping/restarting containers retains demo records; `docker compose down -v` resets LOCAL demo DB only.
6. Verify API doesn't expose `/v1/dev` when APP_ENV is not `local` before any public staging use.

## Current checks

Choose Store A to load the seeded Cedar Candle on a fresh volume. Create a draft to check server-side pricing. Store B starts empty. The demo button remains a separate local fixture. See the [PRD 02 closeout](../prd-02-closeout.md) for reproducible test commands, scope and rollback.
