# PRD 09 handoff — Security, monitoring, backups and recovery

Start with TB-09.1 only. Verify that the selected branch contains the [PRD 08 changes](prd-08-closeout.md) before starting. Read AGENTS.md, README.md, docs/architecture, applicable ADRs, PRD_09 in the implementation pack and the [Slack plan](slack-agent-plan.md). Confirm repository visibility against ADR 0001 before any real merchant onboarding.

## First exercise

Trace one synthetic API failure from the client request ID through sanitized diagnostics to a local alert receiver. Inspect api/src/telemetry.rs and scripts/diagnostics before adding instrumentation. Use disposable tenants, restricted credentials and loopback services.

1. Trigger a controlled failure without exposing a production debug route. Capture the request ID and match it to the trace.
2. Check the alert for the route template, impact, request ID and a safe trace link. Inspect every output for tokens, headers, request bodies, personal data and tenant identifiers.
3. Repeat the failure to test deduplication. Verify an independent failure remains visible. Simulate receiver downtime and confirm bounded retries and normal API behavior.
4. Save a sanitized alert sample, correlation evidence, commands, files, test results and rollback steps in docs/tb-09-1.md. Disable the sender and confirm local diagnostics still work.

Local delivery leaves Slack verification open. Obtain explicit authorization for the destination and external test before sending anything. Record actual delivery separately and stop before TB-09.2 if acceptance is incomplete.

Keep PRD 05 deferred work, the PRD 07 human pilot and live agent dispatch paused. No production credentials, merchant records, restores into shared databases or deployments are needed for this exercise.
