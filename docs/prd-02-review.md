# PRD 02 engineering review

December 15, 2026. Local engineering evidence only. The five tracer acceptance criteria and the full release gates have different scopes. See [02.9 closeout](prd-02-closeout.md) for the final local run and review gates.

## Tracer evidence

| Tracer | Evidence | Boundary |
| --- | --- | --- |
| [02.1](tb-02-1.md) · b884d70 | Product read from PostgreSQL through the dashboard | Synthetic owners |
| [02.2](tb-02-2.md) · b323b57 | Product create and edit, validation, transactional audit | Name and slug only |
| [02.3](tb-02-3.md) · 25bf4ad | Bidirectional access denial through HTTP and direct runtime SQL | Assumes a trusted subject |
| [02.4](tb-02-4.md) · 71d690e | Atomic drafts, concurrent retry, snapshot and outbox rollback | No inventory or payment side effects |
| [02.5](tb-02-5.md) | Two API versions on the upgraded database | One local migration boundary |

## Follow-up checks

[02.6](tb-02-6.md) covers money and quantity properties for current draft orders. Add arithmetic overflow checks when order totals are implemented.

[02.7](tb-02-7.md) verifies forced row security and effective runtime grants on eight tables, including negative checks for audit, orders, lines and events. The subject still comes from local fixtures. Keep real business records outside the local demo policy.

[02.8](tb-02-8.md) adds cursor pagination, consistent error envelopes and server-generated correlation IDs. Live response contract checks passed locally and are wired into the workflow. Hosted execution remains unverified.

## Remaining PRD 02 work

**Review and deployment evidence.** Run the compatibility check against retained release revisions, preserve the results with the review and run hosted CI. The local script needs Git history for both commits. Preserve those refs if squash merging. Verify restricted role grants, migration permissions, deploy limits, cost controls and the absence of direct database credentials in actual storefront deployments before release. The dashboard uses HTTP. Storefront code and permissions live outside this checkout. Prior budget alerts do not enforce a hard spending cap. Shared API and schema changes require operator review.

## Storefront routing dependency

[ADR 0002](decisions/ADR-0002-storefront-api-routing.md) requires healthy API destination selection and automatic backup. Track implementation in the [PRD 06 addendum](prd-06-api-failover.md) before automated storefront generation. No failover test is claimed in PRD 02.

## Dependencies to track explicitly

| Area | Current boundary | Follow-up |
| --- | --- | --- |
| Identity | Bearer fixtures are public, routes local only. Database subject settings are trusted inputs. | PRD 03 verifies Firebase tokens, maps subjects, implements roles, invitations and revocation. Replace the local-only identity policy before exposure. |
| Catalog and inventory | A seeded price, draft snapshots and no stock reservation | PRD 05 adds variants, inventory, carts, discounts, totals and concurrent last-unit tests. |
| Payments | No payment or refund persistence or facade. Draft status is the only order state. | PRDs 04 and 05 must agree on refund schema and order state transitions before payment logic ships. |
| Events and jobs | The outbox stores order creation. Order retries use a unique business, actor and key tuple. | Define reusable idempotency storage for other operations. Verify duplicate delivery, consumer deduplication and worker retries with PRD 10. |

These dependencies overlap PRD 02's stated scope. Later PRDs describe fuller workflows. Their existence does not satisfy PRD 02 by itself. Decide which foundations must land here and which can be tracked as explicit deferrals. The proposed scope boundary is recorded in the closeout for operator review.
