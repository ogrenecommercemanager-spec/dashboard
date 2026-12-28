# PRD 05 · Proposed follow-up tracers

**Tabled.** Resume when Andrew has started work and chooses a budget. These are proposals. No provisioning, subscription, deployment or recurring workers are authorized by this list. The first eight tracers remain the local baseline.

## Storage and cost decision

Use the existing PostgreSQL database for image ownership, product links, display order, processing state, quotas and durable jobs. Store image bytes in private object storage. Start with an on-demand local S3-compatible container and synthetic images. Use a small storage interface for bounded uploads, reads, metadata checks and deletion. Test provider-specific differences before rollout.

AWS S3 is the candidate for a future pilot. Compare it with a provider in the API's region and cloud before selecting one. Include cross-cloud traffic, storage, requests, processing, logs and delivery in a monthly estimate for typical and abusive traffic. Start without a CDN. Consider one only after measuring traffic. Never expose originals or grant anonymous bucket access.

Before any paid trial, agree on a monthly budget, merchant quotas, upload rate and size limits, worker concurrency, retention and a shutdown procedure. An alert cannot cap spend. Test enforcement locally. Review hosted services and costs separately with Andrew after employment begins. No second database is planned.

## Proposed sequence and acceptance checks

Run one tracer at a time. Each row ends in an observable merchant or buyer result. Use two synthetic stores, check foreign reads and writes, keep generated clients synchronized, and record test evidence and a disable path before proceeding.

| ID | Deliverable | Pass condition |
| --- | --- | --- |
| 05.9 | Upload one product photo from the dashboard to local S3-compatible storage. Verify catalog permission and reserve quota before issuing a short-lived upload scoped to a fresh, server-generated staging key. | Merchant sees pending status. Expired, oversized and foreign uploads fail. No staged image is public. A reused upload cannot replace an accepted image. |
| 05.10 | Show a safe storefront thumbnail. An isolated worker reads the exact staged version, checks actual format, bytes and decoded pixel limits, strips metadata and re-encodes a derivative. | Good images render. Spoofed, corrupt or oversized files show a fallback. Replaying the job creates one result. Stop after four attempts and allow manual review. |
| 05.11 | Manage galleries from dashboard and iOS. Select cover, reorder, replace, unpublish and remove photos. | Only published derivatives are served. Test stale edits, quota release, abandoned uploads and cleanup that preserves referenced objects. |
| 05.12 | Manage categories, multiple variants and publish status. Keep AI-assisted descriptions in draft pending authorized publication. | Buyers see only published choices with correct prices and stock. Duplicate merchant SKUs fail and edits preserve purchase history. |
| 05.13 | Save a multi-SKU cart and apply merchant discount codes. | Restore quantities and recalculate on the server. Reject expired codes, prevent excess discounts and reserve all lines atomically under contention. |
| 05.14 | Configure domestic shipping zones, flat rates and pickup per store. | Test matching and overlapping zones, pickup, unsupported addresses and changed rates. Block unserviceable delivery and require approval for changed totals. |
| 05.15 | Configure tax using synthetic jurisdictions, product classes and effective dates. | Test taxable and exempt goods, discounts, shipping, pickup, rounding and refunds. Missing rules block checkout. Preserve the applied rule version and amounts. Validate the pilot jurisdiction and merchant obligations before real sales. |
| 05.16 | Connect guest checkout to provider test payment and confirmation. | Recheck every displayed component before payment, including equal-total substitutions. A mismatch blocks payment until fresh approval. Webhook replay creates one paid order and one logical confirmation. |
| 05.17 | Complete order detail, cancellation and refund requests across web and iOS. | Test partial refunds, cancellation racing shipment, role restrictions, explicit restocks and immutable historical lines. |
| 05.18 | Show merchant sales reporting over a selected date range. | Reconcile sales, discounts, shipping, tax, refunds and net totals with ledger fixtures across time-zone boundaries. Exclude unpaid drafts and other stores. |
| 05.19 | Exercise hosted image delivery in isolated staging after budget approval. | Repeat upload, isolation, processing and deletion checks. Measure costs, test the upload kill switch, remove trial objects and verify remaining resources. |
| 05.20 | Validate provider email with approved test recipients and a bounded worker schedule. | Verify delivery, bounce handling, duplicate suppression, manual recovery and the ability to pause sends without affecting payment. |
| 05.21 | Validate APNs sandbox delivery on a test device with consent, token rotation and sign-out revocation. | Verify closed-app delivery and lock-screen privacy. Revoked users and reassigned devices receive nothing. |

## Dependencies and rollback

05.9–05.18 can use local fixtures without a hosted storage account. Shipping and tax can be designed independently of photo storage. Reuse the existing notification outbox for customer and staff communication. Keep image processing on its own bounded jobs in the same database. Hosted trials require separate approval and do not authorize production.

Pause uploads and workers before disabling media reads. Show the fallback and retain referenced originals. Disable affected shipping or tax configurations by blocking new checkout for unsupported orders. Preserve previous order snapshots and reconcile pending payments before retrying. Stop provider workers independently of checkout.
