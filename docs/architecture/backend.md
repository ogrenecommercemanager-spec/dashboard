## Current module structure (TB-01.1)

The Rust API uses a modular monolith architecture. All API modules are compiled into one application and deployed together.

```text
api/
├── src/
│   ├── main.rs
│   ├── lib.rs
│   ├── app.rs
│   ├── state.rs
│   ├── error.rs
│   └── businesses/
│       ├── mod.rs
│       ├── handlers.rs
│       ├── models.rs
│       ├── service.rs
│       └── repository.rs
├── migrations/
└── tests/
    ├── business_db.rs
    └── business_http.rs
```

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

### Adding a new API feature

When implementing a new domain capability:

1. Define the data structures and request/response models.
2. Implement database operations in the repository.
3. Implement validation, business rules, and transaction coordination in the service.
4. Implement HTTP handlers that call the service.
5. Register endpoints through the router.
6. Add focused integration tests for successful and rejected operations.
7. Update API contracts and architecture documentation when necessary.

Do not place arbitrary SQL queries or substantial business logic directly in HTTP handlers.

### Staging API checks

The API listens on the platform-provided `PORT` and defaults to `8080` for local development. Use `GET /healthz` to check the HTTP process and `GET /readyz` to verify that the runtime identity can query `public.businesses`. The readiness check reads zero rows and returns HTTP 503 when the query fails or exceeds two seconds.

Set `APP_ENV=staging` and deploy the API with authenticated invocation in `us-east1`. Use the `oem-staging-api` service account with a Cloud SQL Auth Proxy sidecar configured for automatic IAM database authentication. Connect the API to the proxy over loopback. Before routing traffic to a new revision, invoke `/readyz` with an authorized identity and verify that `POST /v1/dev/seed-business` returns HTTP 404. If either check fails, keep traffic on the previous revision.

### Current limitations and planned improvements

TB-01.1 establishes the basic module architecture and verifies local database and HTTP behavior.

The current development endpoints are unauthenticated and must never be exposed publicly. Authentication, tenant isolation, capability-based authorization, structured API contracts, and more comprehensive observability will be introduced in subsequent PRDs.

### Architectural decision

The platform begins as a modular monolith rather than independently deployed microservices.

Modules should maintain clear domain boundaries so that individual components can be extracted into separate services if future scaling or operational requirements justify it. Deployment independence is not currently required between backend modules.
