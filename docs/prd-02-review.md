# PRD 02 engineering review

December 15, 2026. Local engineering evidence only. The five tracer acceptance criteria and the full release gates have different scopes. Keep PRD 02 open for the remaining checks and record any agreed deferrals before sign-off.

## Tracer evidence

| Tracer | Evidence | Boundary |
| --- | --- | --- |
| [02.1](tb-02-1.md) · b884d70 | Product read from PostgreSQL through the dashboard | Synthetic owners |
| [02.2](tb-02-2.md) · b323b57 | Product create and edit, validation, transactional audit | Name and slug only |
| [02.3](tb-02-3.md) · 25bf4ad | Bidirectional access denial through HTTP and direct runtime SQL | Assumes a trusted subject |
| [02.4](tb-02-4.md) · 71d690e | Atomic drafts, concurrent retry, snapshot and outbox rollback | No inventory or payment side effects |
| [02.5](tb-02-5.md) | Two API versions on the upgraded database | One local migration boundary |

## Remaining PRD 02 work

1. **Money and quantity properties.** Add generated tests over positive and invalid quantities, integer boundaries, currency mismatches, price preservation and partial-failure rollback. The order examples exercise selected cases. Test arithmetic overflow when totals are introduced. Keep integer minor units throughout.
2. **Tenant policy coverage.** All eight current tables have forced row policies. Existing tests cover product reads and writes, membership, revocation, pooled reuse, hidden businesses, draft visibility and line immutability. Add direct negative tests for forged audit actors and foreign targets, cross-store order and outbox inserts, and user and membership visibility. Assert policy and grant coverage whenever tables are added. The local demo policy permits explicitly marked demo records. Real tenant data must stay outside that path.
3. **Contract and request handling.** The workflow regenerates TypeScript and Swift and compares tracked output. Add automated response and error checks against OpenAPI, including required headers and negative cases. The generator supports a subset of OpenAPI. Add stable pagination to the product list and update the dashboard and both clients together. Standardize correlation IDs on successful reads and error paths, including framework rejections, and request tracing. The legacy demo has a separate error shape.
4. **Review and deployment evidence.** Run the compatibility check against retained release revisions, preserve the results with the review and run hosted CI. The local script needs Git history for both commits. Preserve those refs if squash merging. Verify restricted role grants, migration permissions, deploy limits, cost controls and the absence of direct database credentials in actual storefront deployments before release. The dashboard uses HTTP. Storefront code and permissions live outside this checkout. Prior budget alerts do not enforce a hard spending cap. Shared API and schema changes require operator review.

## Dependencies to track explicitly

| Area | Current boundary | Follow-up |
| --- | --- | --- |
| Identity | Bearer fixtures are public, routes local only. Database subject settings are trusted inputs. | PRD 03 verifies Firebase tokens, maps subjects, implements roles, invitations and revocation. Replace the local-only identity policy before exposure. |
| Catalog and inventory | A seeded price, draft snapshots and no stock reservation | PRD 05 adds variants, inventory, carts, discounts, totals and concurrent last-unit tests. |
| Payments | No payment or refund persistence or facade. Draft status is the only order state. | PRDs 04 and 05 must agree on refund schema and order state transitions before payment logic ships. |
| Events and jobs | The outbox stores order creation. Order retries use a unique business, actor and key tuple. | Define reusable idempotency storage for other operations. Verify duplicate delivery, consumer deduplication and worker retries with PRD 10. |

These dependencies overlap PRD 02's stated scope. Later PRDs describe fuller workflows. Their existence does not satisfy PRD 02 by itself. Decide which foundations must land here and which can be tracked as explicit deferrals. The next small change I recommend is the generated money and quantity test suite.
