# PRD 05 · Catalog, inventory, orders and fulfillment

[PRD 05 closeout and remaining release gates](prd-05-closeout.md)

## Paste into a new Codex conversation

> Resume OEM in /Users/andrewogren/.codex/worktrees/tb041/OEM. Read AGENTS.md, README.md, docs/architecture/, docs/decisions/, docs/prd-04-closeout.md and docs/prd-05-handoff.md. Read the original PRD 05 and implementation order linked below. Verify the working tree before changing anything. Preserve uncommitted and untracked work. Compare the existing catalog, order and payment paths with the PRD. Give me a concise gap assessment and propose the smallest TB-05.1 slice for review. Keep PRD authorship with Andrew and ChatGPT on the laptop. No Stripe account changes, production access, recurring worker or Slack messages. Use synthetic data. Stop on a failed acceptance test.

## Establish the baseline

The last working copy was on codex/tb041. The Desktop checkout can differ. Check worktrees, branch, status and merge history before choosing a base. A fresh branch from main can omit local PRD 04 work. Avoid resets or copying over another checkout. Review any conflict with Andrew.

Read the [implementation order](/Users/andrewogren/Desktop/website_platform_all_14_prds/PRDs/00_README_implementation_order.md), [original PRD 05](/Users/andrewogren/Desktop/website_platform_all_14_prds/PRDs/PRD_05_catalog_orders.md) and [original PRD 04](/Users/andrewogren/Desktop/website_platform_all_14_prds/PRDs/PRD_04_stripe_checkout.md). These are local references on Andrew’s Mac. Use the [04 closeout](prd-04-closeout.md) for newer payment decisions. Check governing foundation documents before resolving any architecture conflicts.

## First proof · TB-05.1

**Show one purchasable SKU at the correct price and availability in a browser.** Start with the [existing product and order work](prd-02-closeout.md), [merchant permissions](tb-03-7.md), [iOS catalog](tb-03-5.md) and [single-line checkout](tb-04-4.md). The owner checkout preview alone does not demonstrate a public listing.

1. Trace a synthetic product from database to Rust to storefront. Identify existing fields, how the store resolves its business, and how availability accounts for reservations and restocks. Reuse working paths. Resolve product-to-variant compatibility before introducing a second stock or price source.
2. Seed one published product and variant. Use a second isolated synthetic tenant with the same SKU to prove merchant-scoped uniqueness and isolation. Keep Andrew’s manually created test records intact.
3. Return only public listing fields for the resolved store. Keep private dashboard operations behind membership and RLS. Keep business rules in services and SQL in repositories. Preserve existing clients and use additive migrations if necessary.
4. Verify the exact price and in-stock badge in the browser. Check zero availability, hidden products, foreign-store requests and absence of private fields. Exercise contract and generated TypeScript/Swift checks for changed operations. Capture redacted request IDs, commands, results and browser evidence.
5. Stop on any failing check. Disable the new listing path or revert its narrow change without deleting variants, historical lines or reservations. Record affected files, risks and rollback before proceeding.

## Remaining sequence from the original PRD

| Tracer | Demonstration | Existing behavior to protect |
| --- | --- | --- |
| 05.2 | Authorized inventory edit updates storefront. Audit immutable movements and reject stale or foreign writes. | [Reservation release](tb-04-12.md) and [refund restocks](tb-04-8.md) must affect availability exactly once. |
| 05.3 | Add and update cart items, validate availability, calculate totals and create a retry-safe draft. | Preserve server prices, immutable lines and fee basis. Test discount limits, rounding and publication changes. Existing fixed tax and shipping are fixtures. |
| 05.4 | Verified payment enables authorized manual shipment and tracking. Web and iOS agree. | Recheck paid balance and remaining units. Deny unpaid or cancelled shipment. Separate employee fulfillment from owner refund permissions. Notifications cannot determine payment status. |
| 05.5 | Two buyers compete for the last unit. Recover after interruption, expiry and delayed completion. | No oversell or duplicate fulfillment. Confirm expiry with the provider before releasing stock. Keep uncertain outcomes held. |

Track coverage for photos and safe upload fallback, categories, publication, manual shipping zones/rates, order detail, confirmation email and sales reporting. Validate pilot tax and shipping rules explicitly. Keep AI descriptions in draft until authorized. Exclude carrier label purchases, international commerce, wholesale, buyer subscriptions and digital licensing. Merchant billing from PRD 04 remains separate.

## Do not restart completed setup

Slack delivery is verified. [Slack planning and operations](slack-agent-plan.md) remain separate. Continuous monitoring is deferred. The [Maple restriction and recovery](stripe-maple-runbook.md) remains a manual follow-up. Do not resolve the verification task, change bank details or run financial tests as part of catalog planning. PRD 06 owns deployment and [API failover](prd-06-api-failover.md).
