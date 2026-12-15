# ADR 0002 — Storefront API discovery and automatic failover

**Status** — Healthy destination discovery and backup are required by the project owner, December 15, 2026. This document sets the design direction. The routing provider, deployment topology, budget and production rollout await review. No automatic failover is running today.

## Decision

Every business frontend calls one stable HTTPS API origin per environment through the shared client. Platform infrastructure discovers eligible destinations and directs new requests to a healthy primary or an approved healthy backup. Switching destinations must work without editing, rebuilding or redeploying any storefront. The API remains one modular Rust application. Both destinations run compatible builds of that application.

```text
Store A frontend ─┐                         ┌─ Primary API
                  ├─ Stable API origin ─────┤
Store B frontend ─┘   health-based routing  └─ Backup API
                                                 │
                       Both use the same authoritative commerce state
```

The client knows the public origin and the store's public identifier. Keep backend addresses, credentials and routing decisions in platform infrastructure. Do not distribute a list of servers, poll each instance from every browser or accept an arbitrary destination from a URL parameter. Every request still resolves the correct store and passes the same authorization rules at either backend.

Prefer managed routing if it satisfies the acceptance tests. This decision covers backend failure behind a reachable origin. Loss of the public hostname, DNS, certificate, routing layer or shared database can still make both paths unavailable. Define any separate regional or edge disaster recovery requirement with PRD 09. A previous release is useful for code rollback but does not establish an independent backup.

## Where this changes the plan

Foundation 02 discourages premature service discovery and ADR-009 defers Kubernetes and a service mesh. PRD 01 explicitly excludes bespoke discovery. This narrower requirement assigns health-based API destination selection to the platform. It adds no custom registry, mesh or per-store backend.

PRD 06 specifies PUBLIC_API_BASE_URL, the shared client, independent releases and a fallback preview domain. The preview domain helps reach a website during domain setup. It cannot reroute an API request. The [PRD 06 addendum](../prd-06-api-failover.md) adds that missing work to the starter. PRD 07 provisions the same environment settings for each store. PRD 09 owns monitoring and recovery drills.

## Routing and fallback rules

1. Keep preview, staging and production separate. A backup must serve the same API major, tenant mapping, authorization policy and authoritative data, including idempotency records. Never fail over to another store, a staging deployment or a stale writable database.
2. Check each backend directly. Use liveness for process monitoring and readiness for routing eligibility. The current /readyz checks a database read. Before rollout, verify route compatibility, required permissions and write readiness separately. An HTTP 200 from /healthz alone is insufficient.
3. After sustained failure, remove the unhealthy destination from new traffic. Avoid rapid switching by requiring sustained recovery and a verified canary before returning traffic. Record the destination, reason, timestamp and release in platform logs. Keep public errors free of internal addresses.
4. Bound the total wait. For safe reads, allow at most one additional attempt across the platform and client combined for a transient connection failure or timeout. Do not treat authorization, validation, conflict or rate-limit responses as an instruction to switch destinations. Never disable tenant checks during an outage.
5. A lost write response has an unknown outcome. Never replay a mutation automatically through the router. Let the client recover only under the operation's documented idempotency or reconciliation contract. Preserve the same key and payload for the same logical order. Give each HTTP attempt a new request ID. Do not promise success until confirmed.
6. If neither destination is eligible, return a safe 503 when the origin is reachable. Show a temporary outage state on timeout or 503. Preserve the cart and pending request key. Disable order submission and payment until recovery. Never claim current availability or use a cached price to authorize checkout. No cross-store or private response cache is permitted.

## Rollback and open decisions

Before enabling traffic, document the health thresholds, total timeout, recovery target, failure domains, shared database dependency, expected standby cost and cost owner. Require a synthetic failure drill. Keep an operator override to pin traffic to a verified healthy destination or enter maintenance mode with both disabled. Reverting the routing policy must preserve the public origin and stored requests. No infrastructure spending, production privileges or deployment is authorized by this ADR.
