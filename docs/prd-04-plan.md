# PRD 04 — Merchant payments and OEM billing

Planning revision · December 17, 2026. This expands the original Stripe checkout PRD and replaces the handoff sequence for planning. These are test terms. Provider configuration and release gates remain unverified.

## Local walkthrough complete

04.1 through 04.14 passed the local simulation including the discretionary transfer extension in 04.10. See the [walkthrough evidence and emergency controls](tb-04-14.md). [Current evidence and remaining gates](prd-04-closeout.md) include partial external Stripe validation and confirmed Slack delivery to three channels. Continuous scheduling is deferred. Deployment remains unapproved. Continue with the [PRD 05 handoff](prd-05-handoff.md).

## December 22 checkpoint

04.1 passed locally. Andrew approved starting 04.2 with the real Stripe restriction and recovery check outstanding. See the [Maple follow-up](stripe-maple-runbook.md). This exception covers sequencing only. Keep the full sandbox walkthrough open.

## Sandbox rates

Use $10 USD per month (1,000 cents) when the subscription is enabled and 0.1% (10 basis points) when the sales fee is enabled. Exercise each independently and together. A $100 eligible sale yields $0.10 after trial and $0 during trial. OEM waives its own fees only.

## What a business chooses

The tier determines features and limits. Within a tier, offer a short list of ways to pay. For example, an online store could choose a higher monthly payment with a lower sales fee, or the reverse, with identical features. Show the monthly amount, percentage, fee basis, trial dates and estimated total at a sample sales volume before acceptance.

| Business | Eligible terms |
| --- | --- |
| Sells through OEM checkout | Monthly only, percentage only, or both |
| No OEM checkout | Subscription only. Hide percentage options and reject them on the server. No Connect account required. |
| Approved permanent free exception | Both charges off, explicitly granted and audited |

Owners can compare examples and request a quote. An existing agreement stays in force until both parties approve a replacement for that business. A public example never authorizes a switch. Keep the public choices limited. As a starting design, show at most two standard offers per tier and handle exceptions privately. An operator can propose revised terms, an owner can counter or decline, and both must agree to the same version before it takes effect. Keep the current agreement active during negotiations.

Operators can enable or disable each charge independently, set the monthly amount and sales rate, apply a time-limited discount, choose a trial duration, grant permanent free access and preserve grandfathered terms. Use approved presets for routine changes. Record the actor, effective date and accepted terms. Missing configuration must never silently grant free access.

## Plan changes require review

Keep pricing stable between reviews. An owner may ask OEM to review an agreement. Only the operator can issue or approve a replacement offer. Allow one open negotiation per business. No automatic changes from sales spikes, trial expiry, projections or the price comparison. An owner counteroffer invalidates earlier approval. Both parties must approve the same business, version, rates and effective date. Preserve the trial history and prior invoices. Recheck eligibility and approvals atomically before scheduling the change. An operator can decline or retain existing terms.

Default to manual review. Do not invent a fixed lockout period or change frequency. Future advisory ML should compare the expected net revenue of eligible offers with keeping the current contract. Keep decisions human and show merchants the full terms before acceptance.

## Two separate payment flows

- **Business pays OEM.** Use a separate Stripe-hosted payment method setup for recurring billing. Stripe holds the card. OEM stores only required provider references, billing status, terms and accounting records. Keep card numbers, security codes and raw payment details out of OEM services, logs, analytics and backups.
- **Buyer pays the business.** Require verified Connect readiness even for stores paying zero sales fees. Calculate the percentage on the server from merchandise after discounts, excluding shipping and tax. Snapshot the accepted rate and fee amount on each order. Use integer minor units and define rounding before checkout. A customer refund must never alter an OEM subscription invoice.
- **First public launch starts the trial once.** Drafts, previews, failed launches, redeployments and republishing cannot start or reset it. The standard trial lasts 60 days. Only the assigned OEM reviewer can extend an active trial. Keep a record of each extension. See the [04.3 local trial checks](tb-04-3.md). Show the first billing date before launch. Waive both OEM charges throughout the trial. Never bill trial sales retroactively. Test the boundary at the exact trial end, including a delayed webhook.
- **Missed payments trigger graduated restrictions.** Notify and retry, then allow a grace period, block new checkout, suspend the public site and finally refer prolonged inactivity for operator review. Informational sites skip the checkout step. Preserve authorized billing recovery, existing orders, refunds and export. Restore only eligible services after payment. Review ownership succession, notices, outstanding obligations, domain release and record retention before closing an abandoned business. Never infer death or delete data from payment failure alone.

## Tracers and acceptance checks

Build one working path at a time. Stop and fix any failed acceptance check before starting the next. Numbers below refer to this revision.

| TB | Demonstration | Pass condition |
| --- | --- | --- |
| 04.1 | Connect one synthetic store and preview a service site without Connect | Owner completes sandbox onboarding. Verify signatures on raw bytes before parsing, map the account to one business and reconcile stale events. Redirects, unknown accounts and forged events cannot grant readiness. Restrictions revoke eligibility. Staff cannot onboard. |
| 04.2 | Choose or negotiate a tier in the merchant and operator dashboards | Two offers give identical feature access. A counteroffer supersedes the previous proposal. Stale acceptance and unilateral switches fail. Non-commerce percentage offers fail through both UI and API. |
| 04.3 | Enroll for monthly billing and publish | Hosted setup produces a billing reference. One trusted publication event starts one trial. Replaying it leaves the end date unchanged. A percentage-only store incurs no monthly invoice. |
| 04.4 | [Buy one discounted SKU through hosted Checkout](tb-04-4.md) | Rust validates totals and stock. Only verified payment matching account, amount, currency and order marks it paid. Tax and shipping never increase the application fee. Test a zero-rate store too. |
| 04.5 | [Replay payment and billing events](tb-04-5.md) | Duplicate and out-of-order charge, refund and invoice events converge to provider state with one ledger effect per action. A billing event cannot mark an order paid. |
| 04.6 | [Advance through trial end and monthly renewal](tb-04-6.md) | Show first charge, renewal and invoice history. Repeat delivery cannot double-bill. Permanent free accounts remain uncharged. |
| 04.7 | [Miss payment, recover or close an inactive site](tb-04-7.md) | Exercise each restriction and recovery with a test clock for both site types. Confirm notice delivery, operator override, succession review and audited removal from public service without automatic record deletion. |
| 04.8 | [Refund a buyer from the dashboard](tb-04-8.md) | Owner issues partial and full refunds. Deny staff and cross-business requests. Retries cannot exceed the original charge. Verify the agreed fee refund policy to the cent. |
| 04.9 | [Change or cancel terms](tb-04-9.md) | Require an approved replacement for pricing switches. Exercise temporary discount expiry, grandfathering, a negotiated shift between monthly and percentage fees, cancellation and switching off commerce. Preserve prior invoices and orders. Reject incompatible future terms. |
| 04.10 | [Explain OEM earnings for a period](tb-04-10.md) | Operator reconciles subscription revenue, application fees, refunds and costs separately from merchant sales and proceeds. Owners see only their own statements. |
| 04.11 | [Drop an order event and an invoice event](tb-04-11.md) | Scheduled reconciliation repairs or escalates both discrepancies. Surface paid orders missing fulfillment work and paid subscriptions still suspended. A second run has no duplicate effect. |
| 04.12 | [Interrupt checkout and billing setup](tb-04-12.md) | Test cancellation, expiry, changed prices, tampering and timeout after provider success. Retrieve the original outcome before retrying. No duplicate payment or subscription. |
| 04.13 | [Simulate dispute, insufficient funds, failed payout and disconnection](tb-04-13.md) | Show the affected operator and owner the next action. Block unsafe checkout while keeping unrelated billing and other businesses intact. |
| 04.14 | [Run the complete sandbox walkthrough](tb-04-14.md) | Compare hybrid, percentage-only, subscription-only and free cases across isolated businesses. Reconcile purchase through refund and trial through renewal or closure. Rehearse disabling new charges while preserving reconciliation. |

## Original sequencing proposal and decisions

The four numbered steps below preserve the initial proposal. PRD 04 proceeded using synthetic catalog fixtures. PRD 05 still needs its own acceptance evidence.

1. Before 04.1, confirm the PRD 03 merge and CI, rerun the two-business baseline, verify sandbox access and document Connect account type, charge model, fee compatibility, liabilities and role permissions. Keep secrets local.
2. Run 04.1–04.3. Use a synthetic publication event until PRD 06 supplies actual deployment confirmation. Verify real launch, suspension and restoration with PRDs 06–07 before enabling billing. Apply inventory, shipping and Connect launch checks only to commerce sites.
3. Run 05.1–05.3 for SKU, inventory and cart. Agree on reservations, expiry, tax, shipping, discounts, rounding and retry keys before 04.4. Run 04.4–04.5, then 05.4 for paid fulfillment.
4. Run 04.6–04.12, then 05.5 for competing buyers and abandoned reservations. Finish 04.13–04.14. Carry both revenue streams into PRD 14. Pricing prediction remains deferred.

Before billing, settle the first payment method deadline, cancellation, proration, notice intervals, suspension and closure timelines. Merchants handle all buyer communication and returns. OEM credits proportional transaction fees for refunds requested through OEM within 24 hours of verified payment. Later refunds remain available with no new fee credit or additional OEM charge. See [inventory and shipment rules](tb-04-8.md). The 04.8 lab uses cumulative buyer refunds divided by captured total and rounds the retained fee to the nearest cent, ties up. The original 0.3% is superseded.

For every tracer, check membership and PostgreSQL RLS on tenant operations, operator authorization separately, negative role cases, cost limits and two-business isolation. Keep OpenAPI and generated TypeScript and Swift clients aligned. Record touched files, commands, focused tests, redacted request IDs, observed results, risks and disable steps in reviewable commits. Distinguish simulations from actual sandbox evidence.

On failure, pause affected new actions, account for already scheduled provider renewals, preserve event and audit records, and reconcile pending work before resuming. Require operator review for shared changes. Public onboarding still requires approved disclosures, validated responsibilities and a separately authorized real pilot purchase and controlled refund.

## Approved follow-up decisions

- OEM can issue a discretionary USD transfer to a connected merchant. Track it separately from buyer refunds and subscription corrections.
- 04.11 runs incremental reconciliation every 15 minutes and full reconciliation daily. Repair only verified discrepancies. Escalate uncertainty. Prefer Slack for immediate critical alerts and one daily digest for routine issues.
- 04.12 reserves inventory and honors the original quote for 15 minutes. Confirm the provider outcome before releasing stock or retrying. Automatically recover verified payments.
- 04.13 allocates dispute costs to the merchant where the Connect configuration allows. Return OEM’s fee on a lost dispute for now. A payout restriction pauses checkout while the site stays online. Flag repeated disputes for human review and preserve indicators for future modeling.
- 04.14 covers every pricing model, failure scenarios, concurrency and retries. Independently pause new checkout, new billing enrollment and new refunds. Keep historical reads, verified events and reconciliation operating. Existing subscriptions need separate provider coordination.
