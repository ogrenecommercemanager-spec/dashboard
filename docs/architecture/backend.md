# Rust API architecture

For every endpoint follow the [API maintenance standard](api.md). The [storefront routing decision](../decisions/ADR-0002-storefront-api-routing.md) describes planned failover.

The Rust API is one modular monolith. Shared middleware supplies request IDs and error responses. The businesses module contains legacy local fixtures. The catalog and orders modules use the tenancy module for local identity, membership and transaction scope.

### Responsibilities

- **main.rs:** Application initialization, environment configuration, database connections, and HTTP server startup. Run `platform-api migrate` separately before starting a staging or production API. Use the migration identity for that command and the restricted runtime identity for the API. Local Compose runs a separate migration job and a disposable fixture job. The local API rejects database owners and RLS bypass roles. See [TB-02.1](../tb-02-1.md).
- **lib.rs:** Exposes application modules for reuse and integration testing.
- **app.rs:** Constructs the Axum router and registers HTTP endpoints.
- **state.rs:** Defines shared application resources, including the PostgreSQL connection pool.
- **error.rs:** Defines reusable API errors and HTTP error responses.
- **handlers.rs:** Extracts HTTP inputs, calls services, and constructs HTTP responses.
- **service.rs:** Implements business rules and coordinates operations.
- **repository.rs:** Owns SQLx database queries and persistence operations.
- **models.rs:** Defines Rust structures representing business records and API data.

### Staging API checks

The API listens on the platform-provided `PORT` and defaults to `8080` for local development. Use `GET /healthz` to check the HTTP process and `GET /readyz` to verify that the runtime identity can query `public.businesses`. The readiness check reads zero rows and returns HTTP 503 when the query fails or exceeds two seconds.

Set `APP_ENV=staging` and deploy the API with authenticated invocation in `us-east1`. Use the `oem-staging-api` service account with a Cloud SQL Auth Proxy sidecar configured for automatic IAM database authentication. Connect the API to the proxy over loopback. Before routing traffic to a new revision, invoke `/readyz` with an authorized identity and verify that `POST /v1/dev/seed-business` returns HTTP 404. If either check fails, keep traffic on the previous revision.

### Current limits

Merchant and demo operations are local only. Synthetic credentials and local policy tests cannot establish production authentication or isolation. PRD 03 supplies verified identity and roles. Staging readiness alone does not establish failover.

### Architectural decision

The platform begins as a modular monolith rather than independently deployed microservices.

Modules should maintain clear domain boundaries so that individual components can be extracted into separate services if future scaling or operational requirements justify it. Deployment independence is not currently required between backend modules.
