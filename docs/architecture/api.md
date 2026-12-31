# API maintenance standard

Use this guide when creating, changing, debugging or retiring a merchant operation. The platform team owns the shared API and client generator. The domain module owns behavior, permissions, tests and compatibility. Storefront teams consume a versioned client through the [shared API address](../decisions/ADR-0002-storefront-api-routing.md).

## Find an operation

Start with [openapi.json](../../packages/contracts/openapi.json). Search its unique `operationId` for the client function, then look up the HTTP path in [app.rs](../../api/src/app.rs). The table below maps today's local operations. OpenAPI is authoritative for the wire format.

| Method and path | Client operation | Rust module and handler | Input | Success |
| --- | --- | --- | --- | --- |
| POST /v1/onboarding/challenge | issueChallenge | onboarding::challenge | — | 200 OnboardingChallenge |
| POST /v1/onboarding/start | startOnboarding | onboarding::start | OnboardingStart | 201 Business |
| GET /v1/onboarding/state | getOnboarding | onboarding::state | — | 200 OnboardingState |
| POST /v1/onboarding/steps/{step}/complete | completeOnboardingStep | onboarding::complete | OnboardingProfile | 200 OnboardingState |
| GET /v1/onboarding/catalog-drafts | latestDraft | onboarding::latest | — | 200 CatalogDraft |
| POST /v1/onboarding/catalog-drafts | reviewDraft | onboarding::draft | DraftCommand | 200 CatalogDraft |
| POST /v1/onboarding/launch | checkLaunch | onboarding::launch | LaunchInput | 200 LaunchState |
| GET /v1/products | listProducts | catalog::list | Optional limit and cursor | 200 Product array, optional X-Next-Cursor |
| POST /v1/products | createProduct | catalog::create | NewProduct | 201 Product |
| PATCH /v1/products/{id} | updateProduct | catalog::update | UUID and ProductChanges | 200 Product |
| POST /v1/orders | createOrder | orders::create | Idempotency-Key and NewOrder | 201 DraftOrder, including replay |
| GET /v1/agent-reviews | listAgentReviews | agents::reviews | Active owner | 200 AgentReview array |
| POST /v1/agent-reviews | decideAgentReview | agents::decide | ReviewDecision | 200 AgentReview, including identical replay |

These routes currently use synthetic owners in local mode. The generated `listProductsPage` helper retrieves one page. `listProducts` retrieves all pages. The two /v1/dev business fixtures and /healthz and /readyz probes are operational helpers outside the merchant client contract. The shop uses packages/contracts/storefront.generated.ts for public GET /v1/storefront/product with store and sku. Private storefront provisioning, domain management and recovery use owner authorization and tenant-scoped database access. Never ship a merchant fixture token in a storefront.

## Where files go

| Location from repository root | Responsibility |
| --- | --- |
| `packages/contracts/openapi.json` | Paths, operation IDs, parameters, security, bodies, response headers, statuses and reusable schemas |
| `api/src/app.rs` and `api/src/lib.rs` | Register routes and domain modules. Keep environment gates explicit. |
| `api/src/<domain>/mod.rs` | Module entry and thin HTTP handlers. For larger modules use sibling `handlers.rs` and re-export the handlers. |
| `api/src/<domain>/models.rs` | Shared request and response structs. Types private to one service may stay in `service.rs`. |
| `api/src/<domain>/service.rs` | Input rules, authorization, transaction scope, idempotency, audit and event decisions |
| `api/src/<domain>/repository.rs` | Parameterized SQL using the scoped database connection |
| `api/src/tenancy/` and `api/src/error.rs` | Shared identity and scope, safe errors and request tracing |
| `api/migrations/<version>_<description>.sql` | New increasing SQLx migration. Preserve applied files and checksums. |
| `api/local/` | Disposable role grants and fixtures only |
| `api/tests/<domain>.rs`, `api/tests/<domain>/` | HTTP, SQL and failure tests. Register nested modules in the parent test file. |
| `packages/contracts/generate.py`, `packages/contracts/check_live.py` | Client generation and real response checks |
| `apps/dashboard/src/catalog.generated.ts`, `packages/contracts/Catalog.swift` | Generated clients, currently covering both products and orders. Regenerate both. |
| `apps/dashboard/src/`, `apps/dashboard/tests/<domain>.spec.ts` | Dashboard workflow and Playwright test. Keep transport in the client layer. |

Reuse an existing domain for related operations. A new endpoint does not need its own deployment, database or merchant-specific copy.

## Naming and wire format

- Use plural resource nouns, lowercase paths and hyphens for multiword segments. Use a major version prefix such as `/v1/order-items/{id}`. Keep routes independent of store slugs, regions and hosting providers.
- Use GET for reads, POST for creation, PATCH for partial changes and DELETE for removal when allowed. Use a unique lowerCamelCase verb and resource for operation IDs, such as `listProducts`, `getProduct` or `updateProduct`. Treat operation IDs as client API names.
- Use snake_case for Rust modules, functions, SQL names, JSON fields and query parameters. Use PascalCase singular schemas and Rust types. Prefer `Product`, `NewProduct` and `ProductChanges`. Keep generated wire keys identical across languages.
- Put identity in Authorization, a resource ID in the path, filters and pagination in the query, and editable fields in the JSON body. X-Business-Id selects a requested scope. Verify identity, active membership and the required capability before access. Apply transaction-local context and RLS. Public reads need their own publication and verified store binding rules.
- Explicitly declare required, optional, nullable and server-owned fields. Reject unknown write fields. Omitted PATCH fields stay unchanged. Reject null unless the contract defines clearing. Validate types, lengths, ranges, tenant consistency and concurrency rules.
- Use UUID strings for resource IDs, UTC RFC 3339 timestamps and integer minor units paired with a currency code. The server supplies prices and totals. Specify numeric bounds in the schema.
- Return the resource directly on success. Use 200 for reads and updates, 201 for creation and 204 for intentional empty responses. Document other statuses explicitly. GET collections use a JSON array, `limit` and `cursor`, and X-Next-Cursor only when more rows exist. Products default to 25 and accept 1–100. Treat returned cursors as opaque.
- Return X-Request-Id on success and failure. Use the same ID in the error body, logs and new audit record. Never log bearer credentials, raw request bodies or sensitive identifiers. Use a stable upper snake case error code, safe message and optional documented details. Clients branch on the code.
- Use 400 for malformed input, 401 for missing or invalid identity, 403 for forbidden scope, 404 for absent or inaccessible resources, 409 for conflicts and 5xx for server failures. Keep a foreign resource indistinguishable from a missing one. Document retry behavior per operation.

## Worked example from the current contract

Create a product with `POST /v1/products`. Placeholders below stand for a local test identity and authorized store. The server assigns the ID.

```http
Authorization: Bearer <token>
X-Business-Id: <business-uuid>
Content-Type: application/json

{"name":"Sage Candle","slug":"sage-candle"}
```

A successful response uses HTTP 201 and X-Request-Id.

```json
{"id":"40000000-0000-4000-8000-000000000002","name":"Sage Candle","slug":"sage-candle"}
```

A duplicate slug within the same business returns HTTP 409. The response header has the same UUID as the error body.

```json
{"code":"DUPLICATE_SLUG","message":"Conflict","request_id":"90000000-0000-4000-8000-000000000001"}
```

A request ID identifies one HTTP attempt. An idempotency key identifies one logical mutation across attempts. For draft orders persist a UUID before sending, reuse it for the same actor, business and input, and expect 409 for different input under that key. Product creation currently has no replay guarantee. After an ambiguous result, reconcile before resubmitting.

## Create, update or retire an operation

1. **Define the change.** Record the domain owner, callers, operation ID, method, path, authorization, input, sample output, errors, retry behavior, migration impact and rollback. Start with a failing acceptance test for one workflow.
2. **Edit OpenAPI first.** Include every response, required header, constraint and example. Increment info.version for a released contract change. Patch versions cover compatible corrections, minor versions cover compatible additions and major versions cover breaking changes. The public URL major changes only for a breaking wire contract. Preserve existing operation IDs.
3. **Check compatibility.** Review old web, iOS and independently deployed storefront consumers. Removing a field, making an input required, changing a unit, reinterpreting a status or changing pagination semantics can break them. Check strict decoders before adding response fields. For incompatible behavior add a parallel version, keep the prior one available, publish migration guidance, identify remaining consumers and agree on removal criteria before retirement. Mark deprecated operations in OpenAPI.
4. **Build one vertical slice.** Apply additive schema changes, least-privilege grants and tenant policies first. Implement repository, service and handler together. Register the route, regenerate clients and connect the caller. Expand the generator if a new schema, header or parameter shape is unsupported. Never silently discard it. The current generator has specialized handling for product pagination and order keys.
5. **Verify.** Cover success, invalid input, missing identity, revoked membership, opposite-store access, empty results, rollback and retry where applicable. Extend the live checker with each new operation and status. Include the new table in the grant tests. Verify older supported clients and the prior API build on the expanded schema where affected.
6. **Release and maintain.** Record commands, results, risks and rollback in the review. Shared backend, auth, payment and database changes require operator review. Roll out compatible server changes before dependent clients. Monitor route, status, latency and request ID. To investigate a report, correlate the request ID with the release and audit record, reproduce on synthetic data and add a regression test. During rollback keep additive schema and compatible clients. Retire old behavior only after the agreed migration criteria are met.

### Verification commands

From the repository root, use the [isolated test setup](../tb-02-1.md) and a disposable Compose stack. The browser and live checks create test records. Never point them at merchant data.

```sh
python3 packages/contracts/generate.py
openapi-spec-validator packages/contracts/openapi.json
swiftc -typecheck packages/contracts/Catalog.swift
(cd api && cargo fmt --all -- --check && cargo clippy --locked --all-targets -- -D warnings && cargo test --locked --all-targets)
(cd apps/dashboard && npm ci && npm run build && npx playwright test)
python3 packages/contracts/check_live.py --disposable-port 8080
```

Set DATABASE_URL to the separate SQLx test database before running Cargo. Use the actual disposable API port. See [02.8](../tb-02-8.md) for Python dependencies and test order. Review generated changes and rerun generation to check for drift. The [compatibility script](../../scripts/check_migration.py) pins a historical pair. Select the actual old and new revisions for a new migration exercise.
