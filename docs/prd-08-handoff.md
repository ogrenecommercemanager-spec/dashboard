# PRD 08 handoff — Merchant interfaces

Start with **TB-08.1 only**. Read PRD_08_merchant_interfaces.md in the implementation pack, the repository rules, [API guide](architecture/api.md), [owner setup](tb-03-1.md), [client parity](tb-03-5.md) and [PRD 07 closeout](prd-07-closeout.md). Use a clean branch containing the PRD 07 changes through this handoff. Verify the merge history first. Dashboard main ended at PRD 05 when this was written. The review branch includes PRD 06 (b1202cd) and PRD 07 (9e82ad2).

PRDs 02–07 supply identity, tenancy, catalog, orders, payments, storefronts and onboarding. Use disposable tenants and synthetic accounts. The [human pilot](tb-07-5-pilot.md) remains deferred. A simulated purchase cannot authorize fulfillment. Keep deferred PRD 05 commerce and live provider work paused.

## TB-08.1 · Prove one product agrees across clients

1. Follow the owner setup above with the demo auth emulator on 19099, a migrated disposable database, restricted API on 18031 and two tenants. Seed one distinctive product in A and a different product in B. Record the expected ID, name, currency and integer price in cents.
2. From apps/dashboard with dependencies installed, leave VITE_ONBOARDING and VITE_PILOT unset. Run `VITE_OWNER=1 OEM_API=http://127.0.0.1:18031 node_modules/.bin/vite --host 127.0.0.1 --port 15131 --strictPort`. From the repository root run `bash apps/ios/run.sh "$DEVICE"` with an available iPhone simulator. Use normal merchant mode. The onboarding harness uses 18074 and parity mode can write data.
3. Sign in as the same owner and select A on both clients. Trace generated listProducts to GET /v1/products. Compare the authorized JSON row with both screens, normalizing dollars and cents. Save a passing contract assertion and two sanitized screenshots showing the same name and price. Exclude tokens and personal data.
4. Try B’s identifier with an A-only account, revoke access and refresh, then switch tenants. Assert server denial where unauthorized and clear stale rows. Exercise loading, empty, error and retry states. Verify generated TypeScript and Swift drift, dashboard build, browser test and simulator run using the API guide. Stop on failure.

## Subsequent slices in order

| Slice | Acceptance evidence and dependencies |
| --- | --- |
| 08.2 · Edit on web | Trace one API mutation. Refresh iOS and the public SKU. Check validation, conflicts and isolation. Use the [matching starter](prd-06-handoff.md) for cedar or birch. A guided shop uses shop-&lt;draft UUID&gt; and FIRST. |
| 08.3 · Fulfill on iOS | Ship one eligible paid sandbox order, refresh web and verify the audit event. Reject duplicate transitions, unpaid orders and unauthorized users server-side. Never use onboarding_rehearsals as payment evidence. |
| 08.4 · Employee navigation | The existing employee can edit catalog and fulfill orders. Review a catalog-only permission change before relying on it. Hide forbidden controls on both platforms and test forged requests, revocation and tenant switches. |
| 08.5 · Review an agent change | Coordinate with PRDs 10 and 11. Present a scoped diff and bind human approval to its exact revision. Test rejection, stale approvals, audit and identical deployment policy across clients. Keep live automation disabled. |

After each pass record files, commands, results, risks, correlation IDs and rollback before proceeding. Keep authorization and transitions on the server with membership and forced RLS. Regenerate both clients together. Disable affected UI and restore compatible builds if needed. Preserve migrations and evidence.

Track remaining release work separately, including dashboard summaries, pagination, offline and conflicting edits, durable push delivery, accessibility, settings, staff and launch parity, supported client versions and App Store review. Shared API, auth, database and payment changes require operator review.
