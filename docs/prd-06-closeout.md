# PRD 06 — Local storefront closeout

All six local checkpoints passed with synthetic stores. **Pilot activation remains blocked.** The two worktrees use codex/tb061. The local Git repositories created for Cedar and Birch are disposable. No merchant repository, domain purchase or production deployment was created. See the [paired review instructions](prd-06-handoff.md) and [next brief](prd-07-handoff.md).

| Checkpoint | Local evidence |
| --- | --- |
| [06.1 — Starter](tb-06-1.md) | Two branded builds, published SKU isolation, responsive browser checks and outage handling |
| [06.1a — Routing](tb-06-1a.md) | Two API processes, stable origin, controlled recovery and a single order after a lost response |
| [06.2 — Provisioning](tb-06-2.md) | Two private local repositories, isolated previews, reuse after failure and membership checks |
| [06.3 — Independent release](tb-06-3.md) | One checked Cedar artifact across three targets, with Birch unchanged |
| [06.4 — Domains](tb-06-4.md) | $20 annual allowance, premium consent, verified routing, deadline queue and transfer handoff |
| [06.5 — Recovery](tb-06-5.md) | Both stores restored without rebuilds, then Cedar-only patch and maintenance when all prior releases were unsafe |

The final browser regression passed in 12.13 seconds. The final two-process drill passed in 54.59 seconds. Both storefronts read from the backup in 3.644 seconds on process loss and 3.981 seconds on readiness loss. The longest measured return was 9.903 seconds. The database confirmed one order, one matching line and one order.created event. Reproduce with the commands in 06.1a and 06.5. Each linked report records files, tests, limitations and disable steps.

## Handoff and remaining release gates

- PRD 07 can use the provisioning contract and local preview exercise. Validate a real private repository provider, reliable job recovery, isolated builds and hosting quotas, throughput and costs for 100 stores before onboarding live merchants.
- PRD 09 needs staging failover drills, alerts, recovery procedures, production TLS and shared failure-domain review. Payment sandbox replay and authenticated buyer checkout remain open.
- PRD 11 can reuse the header-only edit policy and release checks. Live use needs authenticated grants and approvals, immutable trusted builds, durable release history and advisory enforcement. The simulated release adapter keeps state in process memory.
- The business owns the domain and OEM retains the code. Validate real registrar pricing and deadlines, ownership terms, DNS, certificate lifecycle, payment reconciliation, secure transfers, scheduled reminders and escalation. Decide trial, cancellation and overlapping-registration terms before spending.
- Keep PRD 05 deferred work paused. Preserve the additive database changes on rollback. No production rollout or privileges are authorized by this closeout.
