# PRD 07 starting brief

Archived after [local engineering closeout](prd-07-closeout.md). Use the [pilot record](tb-07-5-pilot.md) when the human walkthrough resumes.

Start from the reviewed pair in the [PRD 06 handoff](prd-06-handoff.md). Confirm both PRs landed or explicitly use their matching review revisions. Read the self-service onboarding PRD, architecture, ADRs and [release gates](prd-06-closeout.md). Recheck dependencies on PRDs 03 through 06, 10 and 11. Keep deferred commerce work paused.

## Proposed first tracer for review

A synthetic verified US owner starts onboarding, creates one business, then resumes on a second device. Trace the dashboard through /v1/me and /v1/businesses to PostgreSQL. Check existing contracts and persistence before adding fields. Use a local identity fixture and document the remaining real verification requirement.

- Repeat a submission after a lost response. Verify one business and one owner membership.
- Resume at the same step with a fresh session. Deny an unrelated account even when it supplies the business ID. Exercise membership and forced RLS separately.
- Record browser evidence and database assertions, test failures and retries, and document how to disable the flow. Stop before the next tracer until these pass.

Keep provisioning behind the local adapter. Defer real accounts, spending, domain registration, deployment and automated code changes. Carry forward the [domain terms](prd-06-handoff.md#domain-policy) and surface renewal responsibility during onboarding. Resolve trial, cancellation and overlapping domain coverage before promising paid service.
