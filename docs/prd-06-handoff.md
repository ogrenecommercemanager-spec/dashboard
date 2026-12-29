# PRD 06 engineering handoff

Review the [closeout](prd-06-closeout.md) and its six linked test reports. The [plan](prd-06-plan.md) records the original intent. Continue with the [PRD 07 brief](prd-07-handoff.md) after review.

## Review both repositories

Both branches are codex/tb061 against main. Review [storefront-starter at 3e0c59a](https://github.com/ogrenecommercemanager-spec/storefront-starter/tree/3e0c59a37302147ba535f2d8f35c90073bcb31f3/shop) first, then dashboard at the revision containing this document. Keep the two checkouts side by side. The starter builds shop separately from its existing preview entry. Check the public client against the dashboard contract before accepting either change.

## Repeat the local checks

Follow [06.1 setup](tb-06-1.md) for dependencies, including Chromium. Use a disposable PostgreSQL 17 admin DATABASE_URL on 127.0.0.1. Tests create temporary databases and processes. From the dashboard repository root run these serially. Filter ignored tests individually because the suite includes a server helper.

```sh
set -e
export OEM_STARTER="$(cd ../storefront-starter && pwd)"
cmp packages/contracts/storefront.generated.ts "$OEM_STARTER/shop/storefront.generated.ts"
python3 packages/contracts/check_policy.py
mkdir -p api/target
cd api
cargo fmt --all -- --check
cargo test --locked --offline --lib tenancy
cargo test --locked --offline --test tenant_isolation
OEM_TEST_BROWSER=1 cargo test --locked --offline --test tenant_isolation public_sku -- --nocapture
for test_name in two_process_drill private_previews independent_release managed_domains recovery_upgrade
do
  cargo test --locked --offline --test tenant_isolation "$test_name" -- --ignored --nocapture
done
```

Confirm each filtered run executes a test. Expect one order after retry, separate Cedar and Birch releases, and maintenance when no safe release remains. Stop on a failure. For rollback, disable the local adapters and revert the paired application changes together. Retain the additive tables and consult each report for recovery details.

## Domain policy

The business owns and may transfer the domain. OEM retains the website code and manages registration and recurring renewals. The subscription includes one domain up to $20 per year. Require permission and explicit business acceptance of the exact excess for each premium purchase or renewal. Preserve existing-domain connections and verify routing before switching. Review the deadline queue in [06.4](tb-06-4.md). A queue entry alone cannot confirm renewal. Reconcile with the registrar before recording success.

## Before a pilot

Both GitHub repositories were public at review time. Resolve the conflict with ADR 0001 before merchant provisioning. The private repositories in the tests are local simulations. Authentication, hosted isolation, registrar payments, reminder delivery and production failover still require validation. See the closeout for outstanding decisions. No live purchases or deployments are part of this handoff.
