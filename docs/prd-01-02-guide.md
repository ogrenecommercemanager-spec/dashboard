# How OEM works after PRDs 1 and 2

Andrew’s guide to the platform, December 15, 2026

Start with one sale in progress. You select Store A and ask for two Cedar Candles. The browser sends a product ID and a quantity. Rust checks whether you can act for Store A. PostgreSQL supplies the current name and price. The API saves a draft, a copy of the line as ordered and a pending event. If the final step fails, none of those records survive. If the response is lost, retrying with the original key returns the same draft.

That is the working local flow. The button does **not** charge a card, reserve stock, send email or ship anything.

## What PRD 1 put in place

| Piece | What it does for you | What was demonstrated |
| --- | --- | --- |
| Platform repository | Keeps shared Rust, dashboard, database changes, API definitions and tests together | A local browser request created a demo business and read it back through the API. |
| Docker Compose | Starts the local environment in dependency order | PostgreSQL retains data in a volume. Today the migration and fixture jobs finish before the API starts. |
| GitHub Actions | Checks proposed changes before review | Deliberately broken Rust and TypeScript checks blocked a test PR. Security checks cover secret detection and dependency advisories. |
| Storefront starter and separate repositories | Lets one store change its design without releasing every other store | A deliberately unhealthy Store A release on public GitHub Pages rolled back while Store B stayed on its release. |
| Staging | Provides a place to exercise the shared service outside a laptop | The PRD 1 API ran on Cloud Run with Cloud SQL PostgreSQL 17 and IAM database authentication. The authenticated readiness check succeeded and the dev seed route was unavailable. |
| Production controls | Separates projects, access and deployment approvals | An approved, tagged Cloud Run test candidate received zero default traffic. The exercise used a dummy secret. Production PostgreSQL was deferred. |

These are historical PRD 1 results from December 13–14. The [production exercise](production-controls-exercise.md) describes the control checks. The original local records are named `docs/prd-01-verification.md` and `docs/prd-01-tabled-items.md` in the original working copy. They are separate from this branch. Public demos established a limited release workflow. Private-source hosting, fully automated private repo provisioning, owned-domain recovery and production database recovery remain follow-ups. The recorded $10 monthly alerts per project notify the cost owner. They do not cap spending.

## Where each part lives

- **Merchant dashboard** — [apps/dashboard](../apps/dashboard) is the management UI. The local address is http://localhost:5173. It sends /v1 requests through the Vite proxy. A shopper’s storefront lives in its own repository.
- **API** — [api/src/app.rs](../api/src/app.rs) directs each request to a Rust module. Handlers translate HTTP, services decide what is allowed and repositories execute SQL. One running application contains all the modules.
- **Database** — [api/migrations](../api/migrations) contains the ordered instructions for changing PostgreSQL. SQLx records which migrations ran and their checksums. Five migrations produced eight application tables. SQLx’s own bookkeeping table is outside that count.
- **Contracts** — [OpenAPI](../packages/contracts/openapi.json) defines what a client sends and receives. The generator builds [TypeScript](../apps/dashboard/src/catalog.generated.ts) and [Swift](../packages/contracts/Catalog.swift) functions. The [API guide](architecture/api.md) explains how to add and maintain operations.
- **Deployment** — [compose.yaml](../compose.yaml) is local. Cloud infrastructure and service controls are separate. PRD 6 will give storefronts a stable API address with [healthy routing and backup](prd-06-api-failover.md). The current proxy does not provide that capability.

## Reading the schema

A **row** is one record. A **primary key** identifies it. A **foreign key** requires a matching row elsewhere. A **unique constraint** prevents a combination from repeating. A **composite key** checks several columns together, for example that an order and its product belong to the same store.

All eight tables have a UUID primary key named `id`. Every column below is required unless marked nullable. An omitted default means the writer supplies the value. PostgreSQL `integer` is signed 32-bit. `timestamptz` represents a moment in time. A default of `now()` records the transaction time.

```text
users ── memberships ── businesses ── products
  │                         │            │
  ├── audit_events ─────────┼────────────┤
  │                         │            │
  └── orders ───────────────┘            │
        ├── order_items ─────────────────┘
        └── outbox_events
```

### 1. businesses — Which store owns the data?

| Column | PostgreSQL type | Rule |
| --- | --- | --- |
| id | uuid | Primary key |
| name | text | Cannot be blank after trimming spaces |
| created_at | timestamptz | Defaults to now() |
| local_demo | boolean | Defaults to false |

The PRD 1 demo button explicitly marks its records as local demos. The runtime can read and create only those rows through the business policies. Store A and Store B are private fixtures, so the demo lookup cannot retrieve them. PRD 3 needs a member-authorized business lookup.

### 2. users — Who is acting?

| Column | PostgreSQL type | Rule |
| --- | --- | --- |
| id | uuid | Internal user ID |
| auth_provider | text | Identity source, currently local |
| provider_subject | text | User identifier from that source |
| created_at | timestamptz | Defaults to now() |

The provider and subject pair is unique. A user can belong to several businesses. No password or Firebase token is stored here.

### 3. memberships — What can that user do for that store?

| Column | PostgreSQL type | Rule |
| --- | --- | --- |
| id | uuid | Membership ID |
| user_id | uuid | References users.id |
| business_id | uuid | References businesses.id |
| role | text | Current commerce checks require owner |
| status | text | Current commerce checks require active |

Only one membership per user and business. Role and status are text, without a database enum. The current checks recognize active owners. Employee permissions and invitations are PRD 3 work.

### 4. products — What is in the catalog today?

| Column | PostgreSQL type | Rule |
| --- | --- | --- |
| id | uuid | Product ID |
| business_id | uuid | References businesses.id |
| name | text | Nonblank display name |
| slug | text | Store-specific URL name such as cedar-candle |
| created_at | timestamptz | Defaults to now() |
| unit_price_minor | integer | Nullable, zero or greater when priced |
| currency | text | Nullable, three uppercase letters when priced |

The pair (business_id, slug) is unique. Two stores can each sell a product called cedar-candle. New and updated slugs use lowercase letters and digits with single hyphens. The migration did not rescan legacy slugs. The pair (business_id, id) is also unique for cross-table references.

Both price columns must be set together or both absent. The fixture stores 1800 and USD for $18.00. The current product API edits only name and slug. New products start unpriced and cannot enter a draft until priced. A three-letter format check does not verify that the currency exists.

### 5. audit_events — Who changed a product?

| Column | PostgreSQL type | Rule |
| --- | --- | --- |
| id | uuid | Defaults to gen_random_uuid() |
| business_id | uuid | Store side of the product reference |
| actor_id | uuid | References users.id |
| product_id | uuid | Must match a product in that business |
| action | text | product.created or product.updated |
| request_id | uuid | Correlates the write to its HTTP request |
| created_at | timestamptz | Defaults to now() |

The API saves the product and its audit event together. The runtime can append the permitted fields. It cannot read, update or delete audit history. The index on business and time supports later reporting. These events identify the action and actor. They do not contain a full before-and-after edit history.

### 6. orders — Which draft did we create?

| Column | PostgreSQL type | Rule |
| --- | --- | --- |
| id | uuid | Order ID |
| business_id | uuid | References businesses.id |
| actor_id | uuid | References users.id |
| request_id | uuid | Original creation request |
| idempotency_key | uuid | Identifies the logical submission across retries |
| status | text | Defaults to draft, the only allowed value today |
| created_at | timestamptz | Defaults to now() |

The combination of business, actor and idempotency key is unique. The same submission can be recovered after a lost response. Reusing its key with different products or quantities gives a conflict. A unique (business_id, id) also lets child records reference an order in the correct store.

### 7. order_items — What did each line look like at order time?

| Column | PostgreSQL type | Rule |
| --- | --- | --- |
| id | uuid | Defaults to gen_random_uuid() |
| business_id | uuid | Shared store for both references |
| order_id | uuid | References the order in this store |
| product_id | uuid | References the product in this store |
| name | text | Name when the draft was created |
| slug | text | Slug when the draft was created |
| quantity | integer | Greater than zero |
| unit_price_minor | integer | Nonnegative snapshot of unit price |
| currency | text | Three uppercase letters |

Each product appears once per store and order. Quantity carries the count. The service rejects mixed currencies. Two Cedar Candles leave one row with quantity 2 and unit price 1800 USD. That implies a $36 merchandise subtotal. The draft does not store a computed total, tax, shipping or payment status. Changing the product later leaves the saved line alone.

### 8. outbox_events — What work should happen after the transaction?

| Column | PostgreSQL type | Rule |
| --- | --- | --- |
| id | uuid | Defaults to gen_random_uuid() |
| business_id | uuid | Store side of the order reference |
| order_id | uuid | References the order in this store |
| event_type | text | Only order.created today |
| created_at | timestamptz | Defaults to now() |

One event per business, order and event type. Recording the event is the last part of the same transaction. The runtime cannot add more lines once that event exists. A future worker can use its ID to recognize duplicate deliveries. The table does not currently send anything or track delivery attempts.

## API quick reference

An endpoint is a method plus a path. GET reads, POST creates and PATCH changes selected fields. The four merchant operations below require an authorized local fixture identity and a business selection. The server checks the membership again on each request.

| Operation | What you send | What comes back |
| --- | --- | --- |
| GET /v1/products | Optional limit and cursor | 200 and product IDs, names and slugs. Default 25, maximum 100. Follow X-Next-Cursor until absent. |
| POST /v1/products | Name and slug | 201 and the saved product. A duplicate slug within the store gives 409. |
| PATCH /v1/products/{id} | Name, slug or both | 200 and the updated product. Missing or hidden products give 404. |
| POST /v1/orders | Idempotency-Key plus product IDs and quantities | 201 and the new or recovered draft with its line snapshots. No client-supplied prices. |

For the two-candle example, the dashboard supplies Authorization, X-Business-Id, Content-Type application/json and a new Idempotency-Key. The body looks like this.

```json
{"items":[{"product_id":"40000000-0000-4000-8000-000000000001","quantity":2}]}
```

The result below uses an illustrative order ID.

```json
{
  "id": "50000000-0000-4000-8000-000000000001",
  "status": "draft",
  "items": [{
    "product_id": "40000000-0000-4000-8000-000000000001",
    "name": "Cedar Candle",
    "slug": "cedar-candle",
    "quantity": 2,
    "unit_price_minor": 1800,
    "currency": "USD"
  }]
}
```

Every HTTP attempt gets a new X-Request-Id. Share that ID when investigating an error. Keep the same idempotency key when recovering the same submission. Those two IDs serve different purposes. The browser keeps the pending key in the current tab, so closing the tab can lose the recovery information.

The other four endpoints support testing and operations.

| Route | Meaning |
| --- | --- |
| GET /healthz | Is the HTTP process alive? Returns ok. |
| GET /readyz | Can the API read the businesses table within the timeout? Returns 200 or 503. |
| POST /v1/dev/seed-business | Create a local Demo Candle Shop. Returns 201 with ID and name. |
| GET /v1/dev/businesses/{id} | Read a marked local demo by UUID. Returns 200 or 404. |

Errors carry a stable code, safe message and request_id. Common responses include 400 for malformed input, 401 for missing identity, 403 for denied scope, 404 for an unavailable resource, 409 for a conflict and 500 for a server failure.

## What keeps businesses separate?

The migration login creates the structure. The restricted runtime login handles requests. The browser never connects to PostgreSQL. Rust checks the selected business against the signed-in identity's active membership. PostgreSQL row-level security (RLS) filters which records that connection may use. Each transaction gets its own temporary subject and business settings, which clear on completion.

The local buttons simulate identity with public fixture credentials. Anyone using this demo can select either owner. Today the order policy also limits access to the creating actor. PRD 3 must supply verified identity and explicit permissions before real merchant access. The [closeout record](prd-02-closeout.md) separates completed checks from remaining release gates.
