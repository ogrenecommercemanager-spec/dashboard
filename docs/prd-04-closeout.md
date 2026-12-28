# PRD 04 · Payments and billing closeout

**Ready to start PRD 05 locally.** All 14 local payment tracers passed. External Stripe coverage is partial. Continuous monitoring remains off by choice. Production readiness, deployment and merge status are unverified.

[Start PRD 05](prd-05-handoff.md) · [Payment requirements](prd-04-plan.md) · [Stripe test record](stripe-maple-runbook.md) · [Slack operations](slack-agent-plan.md)

## Evidence by environment

| Area | Evidence | Limit |
| --- | --- | --- |
| [04.1 Connect](tb-04-1.md) | Cedar completed hosted onboarding. Signed readiness notifications delivered twice per event produced one record per ID. | Cedar used manual mapping. Maple still needs a same-account restriction and recovery observation. |
| [04.2 pricing](tb-04-2.md) and [04.3 trial](tb-04-3.md) | Local tests covered reviewed agreements and one 60-day trial starting at first trusted publication. | Real publication and restoration depend on later storefront work. |
| [04.4 checkout](tb-04-4.md) and [04.5 ledger](tb-04-5.md) | Cedar paid $100 in hosted sandbox checkout. The signed event matched one capture. Two reconciliation runs queued one fulfillment task then made zero changes. | No shipment. Duplicate account events do not prove duplicate hosted checkout delivery. Card-only presentation remains unconfirmed. |
| [04.6 renewals](tb-04-6.md), [04.7 arrears](tb-04-7.md) and [04.9 changes](tb-04-9.md) | Stripe test clocks showed one $10 payment and one overdue invoice recovered by manual retry. Both test subscriptions were cancelled. Local tests covered terms changes, restrictions and closure. | Automatic retry timing, portal access and actual notice delivery remain open. |
| [04.8 refunds](tb-04-8.md) and [04.10 statements](tb-04-10.md) | Cedar refunded $100 and credited 10¢, matching the statement. Maple partial refunds credited 2¢, 3¢ and 5¢. Cedar received one $1.25 test transfer after retry. | Cedar’s refund preceded the revised inventory policy. Verify current credit cutoff, shipped returns and restored stock externally. Transfer capability varies by merchant. |
| [04.11 reconciliation](tb-04-11.md) and [04.12 reservations](tb-04-12.md) | Offline tests repaired a missed order and invoice once, exercised lost responses and confirmed expiry. Andrew confirmed sandbox phone delivery and both routed Slack tests. | Simulated time and one-shot delivery only. No persistent worker or remote availability guarantee. |
| [04.13 exceptions](tb-04-13.md) and [04.14 rehearsal](tb-04-14.md) | Simulated disputes, payout holds, disconnects and separate pause controls passed. | Actual liability, provider costs, balance movements and emergency behavior need separate sandbox evidence. |

## Contracts that carry into catalog work

- **Pricing.** The lab uses $10 monthly and/or 0.1% of discounted merchandise, excluding tax and shipping. Waive OEM fees during the trial. Preserve accepted versions. Owners can request changes and both parties must approve replacements. Never auto-switch a merchant.
- **Order truth.** Use server-calculated cents, immutable purchase snapshots and verified provider state. A redirect cannot mark an order paid. Billing invoices, buyer payments and discretionary operator transfers have distinct effects.
- **Stock.** Reserve for 15 minutes from database creation. Confirm expired and unpaid before release. Keep uncertain stock held. Reconcile verified payment once. Recheck paid balance and remaining units under lock before shipping.
- **Refunds.** Merchants can still refund after 24 hours. A request through OEM strictly before 24 hours from the first verified capture ledger timestamp qualifies for proportional fee credit. Later refunds earn no new credit or penalty. Preserve prior credits. A full unshipped refund cancels queued work and restores remaining stock. Partial unshipped cancellations specify units. After shipping, count only newly confirmed sellable returns. Review external refunds manually.
- **Authority.** Preserve membership, RLS and independent operator controls. Agents cannot initiate financial actions. A payout restriction blocks new checkout while the site stays online.

## Outstanding operator work

1. **Maple only.** Last recorded bank verification deadline was January 5, 2027 at 05:36:21 UTC (January 4 at 11:36:21 PM Central). No reminder or listener is running. Recheck the provider first. Preserve the task until evidence is captured. Follow the [Maple recovery procedure](stripe-maple-runbook.md) to compare capabilities, signed delivery, stored readiness and checkout denial before and after recovery. Record any missed transition as unobserved.
2. Before a pilot, close the external gaps above, validate tax and shipping, confirm default onboarding and return behavior, verify refund and fulfillment integration, and review release controls. A separate operator decision is required for live payments.
3. Defer continuous reconciliation until a persistent synthetic scope, restricted database and private state are available. See the [worker runbook](tb-04-11.md). Keep the separate health dashboard and future agent hosting outside PRD 05.

## Verification and rollback

The [local walkthrough](tb-04-14.md) records 31 Rust tests, 422 owner-mode response checks and nine Chromium runs. The later worker run recorded six Python tests. These are historical results. This documentation pass reviewed Markdown and checked links and decision numbering only. No application tests or external actions ran.

For a payment incident, use the [four pause controls](tb-04-14.md), preserve signed intake, ledger, reservations and retry keys, and check existing provider sessions separately. For documentation rollback, revert only the Markdown edits from this pass and remove the two new handoff/closeout files together with their links. Preserve unrelated work.
