# PRD 08 handoff — Merchant interfaces

**Review branch** `codex/tb085` includes all five tracers. Start with the [closeout](prd-08-closeout.md), [acceptance plan](prd-08-plan.md) and [API guide](architecture/api.md). The baseline 6e3b216 was merged in PR #13. Earlier branch names in the evidence identify local checkpoints. Use the final branch to reproduce them.

## Reproduce the review

1. Follow [08.1 setup](tb-08-1.md) with PostgreSQL 17, demo authentication, the restricted runtime role and synthetic businesses only. Apply all three migrations before refreshing runtime grants. Keep the migration account separate from the running API.
2. Run the linked checks in order from the closeout. Use a fresh database per fixture set. The web owner app uses port 15131, the API 18031 and the emulator 19099. For [08.2](tb-08-2.md) use the matching starter export at 3e0c59a. No starter changes are required.
3. Use an available iPhone simulator. The Swift exercises drive session methods. Review the screenshots and separately test taps, accessibility and physical device behavior before release.
4. Check the server outcomes after switching businesses and revoking access. Compare the stored price, shipment event count and simulated review receipt with the displayed values. Stop on any mismatch and retain sanitized request IDs.
5. Stop local processes and remove only disposable fixtures. Keep review decisions and fulfillment history intact in any persistent environment.

Continue with the [PRD 09 handoff](prd-09-handoff.md) after review.
