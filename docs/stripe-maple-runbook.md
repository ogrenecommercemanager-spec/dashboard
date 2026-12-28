# Stripe Connect · Maple sandbox recovery and test record

Maple checkpoint December 22, 2026. Cedar follow-up December 23. See the [current closeout](prd-04-closeout.md) for subsequent local refund and inventory changes. All times in the event log are Central Standard Time on December 21 unless marked UTC. The account is fictional. Keep production, the platform sandbox and the merchant login separate.

## Resume here

Maple uses US Accounts v2, Individual, full Dashboard, card payments, Stripe collecting fees, losses and requirements. The platform sees Alex Maple and the merchant Dashboard may display accessible.stripe. Match the sandbox account suffix 5tPl and the synthetic mapping before testing. The original successful test payout account ended in 6789. The replacement ends in 9992. Leave it in place.

At the last check Stripe reported a bank ownership task assigned to the user. Its summary deadline is **2027-01-05 05:36:21 UTC** (January 4 at 11:36:21 PM CST). The Dashboard shows January 5. Check the API again because deadlines can change. Payouts and cards were still active on December 22. The latest saved ready snapshot alone cannot establish current eligibility. A local listener stopped overnight. No background monitor or scheduled job is in place.

**Open evidence** — capture the actual restriction and subsequent recovery on Maple. The technical owner should start the listener before the deadline if possible. Andrew handles merchant login and hosted forms. If the deadline already passed, inspect the current state before touching the task. Preserve the active task until evidence of the restriction has been recorded.

## What took time and how to avoid repeating it

| Observation | Decision for the next run |
| --- | --- |
| A new platform login and sandbox replaced earlier credentials. Platform login failed on a merchant remediation link. | Check the sandbox banner and account suffix first. Use the regular Chrome profile for the platform and a separate private session for the fictional merchant. A platform owner cannot be assumed to be the merchant. Keep the password in a password manager. |
| Original OEM hosted link stopped at login two-step authentication. A fresh Dashboard merchant reached personal details. | Record the exact screen and account type. The published 000-000 is for test prompts. Never guess real MFA codes or reuse Link checkout test instructions. The original rejection remains unexplained. Crop address bars, codes and personal fields before sharing evidence. |
| Pre-enabled accounts had no further requirements. A completed hosted account also had none. | Inspect requirements before choosing a test. Incremental collection can leave later fields outstanding but cannot manufacture them. Do not attribute empty requirements to a collection option without inspecting the link request. |
| The merchant name failed descriptor validation. | Keep the suggested values derived from the test URL. Avoid unrelated edits during a single-variable test. |
| The platform showed Restricted while both capabilities were active. | Capture both capability statuses and the exact requirement impact. A dashboard badge, redirect, successful test charge or HTTP 200 alone cannot establish readiness. |
| The platform bank menu offered Block and a remediation link. | Avoid Block. It applies to the bank across the platform. The merchant can edit the test payout destination under Settings → Linked accounts and payouts. A remediation link can land on Account status with no tasks. |
| A CLI listener worked in the evening and stopped overnight. | Check listener process, forwarding target, recent delivery and API health separately. A successful CLI retrieval proves read access only. Never assume a local laptop captured events while asleep. |
| Disk pressure delayed the setup. | Compare docker system df with container usage before cleanup. Stopped containers were only about 17 MB while unused build cache exceeded 10 GB. Preserve database volumes and unrelated containers. Get approval for cleanup. |

## Reproduction with a separate fixture

1. Start with [setup](stripe-setup.md) and an isolated test business. Use the OEM owner Payments button to test application onboarding. For independent Stripe diagnosis the platform can create a Merchant with card payments, United States, Individual, Stripe Dashboard access and Stripe responsibilities. Save which entry path was used. Creating it manually does not test automatic OEM binding.
2. For a new test identity use a unique fictional email and test data only. Maple used Alex Maple, 01/01/1901, address_full_match, San Francisco CA 94105, ten zeros for phone and four zeros for the SSN suffix. Stop if the screen asks for actual credentials or identity documents. Never submit personal details for a fixture.
3. Maple used clothing retail and https://accessible.stripe.com. Stripe suggested ACCESSIBLE.STRIPE.COM and ACCESSIBLE. Use the test routing value 110000000 with 000123456789 and manual payouts. The test UI included Radar Pro. Skip optional Climate and Tax for this scenario. Re-evaluate all product pricing before live use.
4. Wait for verification to settle. Read full capabilities and requirements. Use a temporary metadata key on this test merchant and remove it to test delivery if a fresh event is needed. Verify both the listener response and the database row. A different business must remain unchanged.
5. Only for a separate US test fixture, changing the payout account to 000999999992 triggers bank ownership review. The number ending 9991 tests automatic verification independently. It is not a documented way to resolve an existing task. Never upload real banking documents. Use [Stripe Connect testing](https://docs.stripe.com/connect/testing?accounts-namespace=v2) for current sandbox values and [Stripe payout failure guidance](https://support.stripe.com/questions/managing-connect-payout-failures) for the scope of Block.

## Event evidence

| Clock | Observation | What it establishes |
| --- | --- | --- |
| 23:17:53 | Metadata update received HTTP 200. No row in stripe_events. | Handler ignored a signed v2.core.event carrying v1.account.updated with related_object.type account. Retrieving that event needed the connected account context. |
| 23:23:07 | Removing metadata after the fix produced a fresh delivery and a ready record. | The matching context and related ID allow a refresh. OEM still fetches Accounts v2 capabilities server-side. Raw snapshot events and mismatched context cannot enable payments. |
| 23:36:16–33 | Payout method created, account/person requirements changed, account updated and v2.core.account[requirements].updated. | The bank change created a currently_due task. Both persisted refresh results were ready. Five deliveries do not imply five state changes. |
| 23:37:25–43 | Further account and requirement notifications. The task moved from Stripe to the user. | The Dashboard lagged. Refreshing later showed Paused soon for payouts and active payments. The API impact identified stripe_balance.payouts. |
| 23:40:40–43 | One approved simulated direct USD 1 payment succeeded using tok_visa_triggerPayoutBlock. Payment events arrived. | No capability loss or new readiness event followed. A currently_due task did not satisfy the documented eventually_due prerequisite in this run. Do not repeat the charge. |

The first request used payment_method_types, which this API version rejected. Stripe also rejected a changed payload under the same idempotency key. We confirmed zero prior intents on this fresh fixture before correcting the request. On any ambiguous retry, first reconcile the original operation. Reuse a key only for identical payloads. A new key can duplicate a charge. Never infer that a network timeout means failure.

## Capture the deferred test

Use the sandbox CLI profile privately. Check its account and livemode=false first. Rebuild the API with migrations embedded. Run migrate with the disposable database administrator, apply api/local/runtime.sql and start the API with the restricted runtime login. Keep test credentials, private links and raw payloads out of Git. Use the exact same mapped database across restart. The database named oem041business is disposable despite the local container name oem041-live.

```sh
stripe --config "$OEM_STRIPE_SANDBOX_CONFIG" listen --all-thin \
  --forward-to http://127.0.0.1:18041/v1/payments/webhooks \
  --forward-connect-to http://127.0.0.1:18041/v1/payments/webhooks
```

Supply the current session signing secret privately to OEM_STRIPE_WEBHOOK_SECRET. Configure OEM_STRIPE_CLI, OEM_STRIPE_SANDBOX_CONFIG, APP_ENV=local, PORT=18041, the local Auth emulator and loopback OEM_DASHBOARD_ORIGIN. Restart the API if the secret changes. Check /readyz. Never publish this listener.

1. Retrieve the mapped sandbox account with configuration.merchant and requirements included. Compare card_payments.status and stripe_balance.payouts.status, status details, minimum deadline, impact, and who owes action. Check the owner GET /v1/stripe/status. If another account is active, stop.
2. After the deadline check for restricted payouts. Record the redacted event reference, timestamp, result, checked_at and payment_ready=false. Pending or unknown also disables eligibility but does not establish restricted. If still active, keep the case open and ask Stripe about sandbox enforcement. Avoid changing the readiness rule to make the test pass.
3. If delivery was missed, a status read after expiry can repair an already checked mapping. Record this as reconciliation, not webhook proof. A new never-checked mapping still needs a signed delivery. Check fresh notifications separately. Do not forge a production or sandbox provider event.
4. Only after capturing loss, open merchant Settings → Business → Account status → Verify your bank account. Use the sandbox document flow Stripe provides. If no test document option is clear, pause and ask support for the supported US individual test method. Do not manufacture a bank statement.
5. Wait for a fresh signed update. Confirm both statuses active, the bank task gone, the warning cleared and OEM ready for the same business. Confirm unrelated tenants unchanged. Stop the local listener and API. Record gaps, including any manual steps, before closing the evidence.

## December 22 engineering checks and rollback

See [04.1](tb-04-1.md) for the original files and baseline. This follow-up touched api/migrations/202612220001_payout_warning.sql, api/local/runtime.sql, api/tests/tenant_isolation/permissions.rs, api/src/connect.rs, api/src/connect/{provider,repository}.rs, packages/contracts/{openapi.json,Catalog.swift,check_connect.py}, apps/dashboard/src/{catalog.generated.ts,Payments.tsx}, apps/dashboard/tests/connect-offline.spec.ts and the four Markdown files linked here including docs/prd-04-plan.md.

The optional payout_warning_at stores only a deadline. It appears for a single currently due bank ownership requirement affecting payouts while both capabilities remain active. Multiple tasks suppress this specific date because the account summary may belong to a different requirement. This is deliberately conservative. There is no background scheduler. A visible Payments panel polls at 15-minute intervals and refreshes on focus. The server rechecks expired snapshots on demand under the account lock. A provider outage fails closed. A future checkout must independently enforce server-side eligibility.

From api run cargo build --locked --offline, cargo test --locked --offline --all-targets with DATABASE_URL pointed at the disposable PostgreSQL test cluster, cargo clippy --offline --locked --all-targets -- -D warnings and cargo fmt --all -- --check. All passed. An initial test run lacked DATABASE_URL. Set the test cluster explicitly. The suite includes role privileges and pooled RLS scope tests. Never point SQLx tests at a shared database.

Regenerate clients with python3 -B packages/contracts/generate.py. python3 -B packages/contracts/check_policy.py, swiftc -typecheck packages/contracts/Catalog.swift and npm run build in apps/dashboard passed. The isolated check_connect.py --browser run passed the owner flow and simulated signed delivery suite. A separate local exercise aged only synthetic checked_at rows by 16 minutes, then changed fake provider state without delivery. Ready → restricted → ready → unknown → ready passed and the other store remained ready. The first helper guard rejected the underscore in the test prefix. No production rows were used.

To disable, stop the temporary API and lab and revert the provider, status response, clients and panel together. Leave the nullable column and event history intact. Keep the signed metadata compatibility fix. No migration reversal or live Stripe change is necessary.

## December 23 sandbox walkthrough

Direct Stripe CLI evidence only. The local signed webhook tests ran separately. No new provider delivery to OEM or ledger match is established. Never replay the December 21 trigger on Maple.

- Matched the synthetic database mapping ending 5tPl. Both capabilities active, ownership verification still due January 5 at 05:36 UTC. Last local event December 22 at 05:37 UTC. Leave the task intact.
- Direct test intent ending mHN86D succeeded for $100. The application fee reference was initially absent and appeared on retrieval. Wait for it before crediting. Buyer refunds of $25, $25 and $50 succeeded with separate fee refunds of 2, 3 and 5 cents. Retrieved totals $100 and 10 cents. No additional sale was needed on retry.
- Test clock ending Glm6 and $10 monthly price ending 8vkt. Both customers trialing on day 59. After day 60 and invoice finalization one paid $10 and the other was past due for $10. Manual retry with a working test method paid the open invoice. Both subscriptions canceled. This does not prove automatic retry timing. No active portal configuration returned.
- $1.25 transfer to Maple rejected for missing capability. Platform available USD stayed at $2.80. Separate US full Dashboard fixture ending yodk requested merchant cards and recipient stripe_balance.stripe_transfers. Restricted at creation for outstanding requirements. Complete sandbox onboarding before retrying a transfer with a fresh destination-specific key. Initial restrictions do not prove an active-to-restricted transition. Review recipient enrollment before changing default onboarding.
- Stripe rejected payment_method_types on hosted setup. Both payment and setup accepted allowed_payment_method_types[]=card and explicit expiry. Buyer session expired unpaid. No hosted payment completion tested. Updated api/src/checkout/service.rs, api/src/pricing/billing.rs and packages/contracts/check_connect.py plus this record. cargo fmt --all -- --check, cargo build --offline --locked, check_connect.py --checkout with CHECKOUT_BROWSER=1 and --renewals under temporary Firebase Auth and Vite passed using oem041offline. git diff --check passed. If incompatible elsewhere stop issuing new sessions and revert both parameters and fixture assertions together. Preserve existing sessions and review pending keys before retrying changed payloads.
- Remaining checks include hosted completion, real signed delivery, fulfillment and stock, balance reconciliation, transfer retry, dispute liability, portal, automatic retry timing, emergency controls and Maple restriction/recovery. No production changes.

## Cedar hosted checkout, December 23, 2026 Central

- Sandbox yodk finished hosted onboarding. The local return server was down. Always retrieve capabilities before retrying onboarding. Cards, payouts and transfers became active with no requirements. The earlier $1.25 sandbox transfer was credited once on a retry with the same key.
- Used a temporary private loopback harness with Firebase Auth emulator on 19099, isolated oem041offline, platform-api on 18042 and a minimal return page on 15141. Manually mapped the fictional merchant to a new synthetic store in pending state. Seeded accepted sales terms past trial and one unit at $100 with no discount, shipping or tax. Automatic account binding and dashboard return UX remain separate checks.
- Ran stripe listen --all-thin to /v1/payments/webhooks and stripe listen --events checkout.session.completed,checkout.session.expired,charge.refunded to /v1/checkout/webhooks with Connect forwarding and session secrets. A temporary sandbox metadata change moved OEM from pending to ready. Removed the key with JSON null. Two listeners delivered the same two signed account notifications ending 0CmCXY and 0Cm1gO twice each. All four responses were 200 and each ID had one database record. No duplicate checkout delivery was forced.
- Used check_live owner calls to create an order and POST /v1/checkout, then paid via hosted sandbox card with Link saving off. Stripe also displayed bank and Klarna options, so card exclusivity remains unproven. Event ending MDqZjG returned 200 and matched the single $100 capture before any reconciliation. Available quantity fell from one to zero through reservation accounting. Ran platform-api reconcile twice scoped to yodk. One task queued then zero changes, no critical findings. No scheduler ran.
- POST /v1/refunds for 10000 cents with prior zero succeeded. Refund notification returned 200. Stripe charge and application fee showed 10000 and 10 cents refunded. Owner POST /v1/statements for December and SQL checks showed one capture, one refund, $100 sales, $100 refunds, 10 cents fees and 10 cents credits. No shipping. The queue row and inventory allocation remained after refund. This observation predates the [revised refund and restock policy](tb-04-8.md). Recheck paid balance before shipping and verify revised restocking externally.
- Only this runbook changed in the repository. Temporary lab scripts outside the repo. Stop listeners, API, return server and emulator, clear temporary signing logs and owner token. Preserve synthetic ledger for review. No live changes. Keep Maple separate.
