# PRD 05 · Catalog, inventory, orders and fulfillment

**Eight local tracers passed. Pilot release remains blocked.** The tests use synthetic stores, payment fixtures, a loopback SMTP inbox and an iOS simulator. The individual paths have evidence. A continuous public buyer journey through a real payment and confirmed external delivery remains unverified.

[Start PRD 06](prd-06-handoff.md) · [Review tabled work](prd-05-tabled-items.md)

## Review map

| Tracer | Local evidence and disable instructions | Commit |
| --- | --- | --- |
| [05.1](tb-05-1.md) | Published default variant with reservation-aware stock, price and tenant filtering | a0aa365 |
| [05.2](tb-05-2.md) | Authorized inventory edits, concurrency checks and movement audit | 28badc8 |
| [05.3](tb-05-3.md) | Single-SKU cart and immutable draft. Changed price components block purchase until reviewed | af6b66b |
| [05.4](tb-05-4.md) | Payment-gated shipment, tracking and pickup. Web and iOS parity | 6922d00 |
| [05.5](tb-05-5.md) | Last-unit contention, interrupted checkout, confirmed expiry and duplicate completion | e7242ca |
| [05.6](tb-05-6.md) | Transactional events, isolated workers, bounded retries, crash recovery and manual repair | 5edda63 |
| [05.7](tb-05-7.md) | Buyer and merchant SMTP messages, stale notification suppression and lost acknowledgment | ba7374a |
| [05.8](tb-05-8.md) | Staff preferences, authorization and device rechecks, closed-app simulator acceptance | 6c5fd19 |

## Final verification

With an isolated PostgreSQL 17 admin DATABASE_URL, local browser dependencies and the Python contract environment, run from api.

```sh
OEM_TEST_BROWSER=1 cargo test --locked --offline --all-targets -- --nocapture
cargo fmt --all -- --check
cargo clippy --locked --offline --all-targets -- -D warnings
git diff --check
```

43 tests passed. Formatting, Clippy and whitespace checks passed. [05.8](tb-05-8.md) lists the additional simulator, policy, OpenAPI and generated-client checks. The dedicated push run preceded the full browser run. A successful simulator submission does not establish lock-screen presentation or external APNs delivery. The simulator and disposable database were temporary. No persistent worker was started.

## Remaining scope and release gates

See [tabled follow-up tracers 05.9–05.21](prd-05-tabled-items.md) for proposed acceptance checks and the budget decision.

1. **Storefront and catalog** — Finish category management, validated image uploads with size/type checks and safe fallback, multi-variant selection and merchant publishing controls. Keep any AI descriptions in draft pending authorized approval.
2. **Checkout** — Connect the public guest journey to provider test checkout and verify the complete buy, confirm, fulfill and refund lifecycle. Address saved carts, multi-SKU reservations and discount codes. Validate merchant shipping zones, manual rates, tax and rounding for the pilot jurisdiction. Current fixed amounts are fixtures.
3. **Merchant operations** — Complete general order detail and cancellation workflows beyond fulfillment and refund controls. Add simple sales reporting and reconcile totals against captures and refunds.
4. **Notifications** — Replace simulator pairing and loopback SMTP with reviewed device registration, sign-out revocation, verified recipient handling, retention rules and provider-specific retry guarantees. Verify settings and consent on devices, delivery, costs and operator recovery. Review worker scheduling and tenant privileges before enabling automation.
5. **Release** — Review local bootstrap views, authentication, forced RLS and migrations under deployment roles. Require operator review before shared rollout. Keep [PRD 06 failover](prd-06-api-failover.md) separate.

To disable locally, pause workers first, disable affected client controls and local routes, and follow the per-tracer grant instructions. Keep reservations, payment history, immutable lines, movement records and delivery keys intact. Reconcile uncertain provider outcomes before retrying. The documentation update adds the tabled list and PRD 06 handoff, with links from this closeout and README.md. Revert the documentation commit independently of runtime changes.
