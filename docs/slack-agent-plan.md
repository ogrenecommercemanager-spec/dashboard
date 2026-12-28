# Slack and agent operations

**Delivery verified. Continuous monitoring deferred.** This is the standalone Slack record for OEM. See the [worker runbook](tb-04-11.md) for technical setup, tests and rollback. [PRD 04 closeout](prd-04-closeout.md) and [PRD 05 handoff](prd-05-handoff.md) track product work.

## 1. Installed and tested

Andrew confirmed the eight-channel workspace. The six operational channels are private. General and random are public within OEM. The seven planned channels are listed under Q12. The extra #random channel is unchanged.

OEM Operations has posting-only incoming webhooks. No message-reading permissions, interactive commands or agent execution were enabled. Mac Keychain holds the three destinations under service OEM_SLACK_WEBHOOK. Never put webhook URLs in chat, browser navigation, shell history or source control.

| Private channel | Keychain account | Confirmed evidence |
| --- | --- | --- |
| #sandbox | OEM-sandbox | Andrew received the initial phone test and the simulated reconciliation summary. Restart and quiet-day checks produced no extra post. |
| #alerts | OEM-alerts | Andrew confirmed the labeled alert routing test arrived. |
| #daily-briefing | OEM-daily-briefing | Andrew confirmed the labeled briefing test arrived. |

### Setup lessons

The local web form rejected the pasted value before any Slack delivery. The exposed URL was revoked and replaced. A hidden Terminal prompt worked. The Keychain command-line read timed out during testing. Native macOS Keychain access succeeded. If troubleshooting, first verify the intended channel received a post, then check channel preferences, Slack snooze and device notification settings. A successful HTTP response alone cannot confirm a phone alert.

## 2. Reconciliation controls

The offline lab repaired missed events. Six worker tests passed with simulated clocks and delivery failures. The two routed tests were one-time posts. No active scheduler, production deployment, remote agent or email fallback is established.

- Use a dedicated private state file per mode and synthetic scope. Single-channel sandbox and two-channel routing are separate modes. Console fallback applies when Slack is unconfigured. Explicit Keychain mode needs valid credentials.
- Critical findings post on detection. A local acknowledgement suppresses the one follow-up on the first scan at least 15 minutes after sending. A Slack reply or reaction has no effect. Acknowledgement grants no authority. Reopened issues get new IDs.
- The first waking scan from 8 AM to before 10 PM local time posts accumulated repair or fulfillment counts if nonzero. Routine resolution notices wait through quiet hours. Full reconciliation still follows the UTC day boundary. The broader business briefing under Q49 remains future work.
- Device settings can silence overnight alerts. A sleeping Mac cannot monitor continuously. Pending delivery survives restart, but an ambiguous remote response can still produce a duplicate.
- Before scheduling, establish a persistent synthetic merchant, restricted database, dedicated worker state and operator-approved runtime. Keep this deferred while development uses temporary fixtures. Stop the worker to disable recurring posts. Preserve state and signed payment intake.

## Future work requiring separate approval

### 3. Add local agent workflows incrementally

1. Start in Codex with one approved tracer and the Q66 skills. Reuse existing instructions. Demonstrate independent review, regression evidence and a concise completion summary. Require Andrew’s approval before adding skills.
2. Before accepting Slack requests, verify workspace and owner identity, reject replayed requests, redact sensitive data and test the stop control. Use synthetic requests to prove that unknown senders, financial writes and unapproved deployments are denied.
3. Exercise one request from phone to local execution and back. Show waiting versus running, expiry at 24 hours, one approval reminder and no action on silence. Recheck permissions on resume. Verify the two-retry limit survives restart. Disable intake and execution independently of monitoring.
4. Test quiet hours, critical escalation and the 8 AM activity-only briefing with a simulated clock. Confirm a quiet day produces no briefing. Keep the separate health dashboard outside this scope.

### 4. Revisit only when workload justifies it

Evaluate on-demand isolated cloud jobs against the $25 monthly ceiling before spending. Require a separate decision for remote execution, email fallback, dedicated specialists, parallel work, automatic rollback, weekly analytics and agent-system recovery. Preserve manual production review under current rules. Keep customer support automation, roadmap ownership, PRD writing and financial actions outside agent scope.

## Decision history

The 85 decisions below record intended behavior. Only the capabilities described in sections 1 and 2 above have delivery or test evidence here.

## Round 1 · Agreed direction

| Decision | What it means for OEM |
| --- | --- |
| Q1 · Communication | Slack is the main place to communicate with agents. Keep the database and API health dashboard as a separate project. |
| Q2 · Mobile access | Future goal once workload justifies hosting — Andrew can initiate and follow urgent work from a phone while the laptop is off. Remote execution must be independent of the laptop. |
| Q3 · Coordination | A lead agent routes work and reports back. Andrew can also address specialists directly. |
| Q4 · PRDs | Andrew creates PRDs exclusively with ChatGPT on his laptop. Routine steps need no Slack prompt. Agents implement and test approved scope independently, one tracer at a time. Fix failing acceptance tests before advancing. Pause for meaningful decisions. |
| Q5 · Authority | Apply the approval boundaries below regardless of where a request originates. |
| Q6 · Conversation | Support ordinary language and spontaneous follow-ups. Templates and commands are optional. |
| Q7 · Portability | Keep business rules, skills, permissions and project history portable across agent frameworks and model providers. |
| Q8 · Operating size | Aim for a small founder-led business. Delegate routine work and add specialists as recurring needs emerge. |

### Authority

Agents may research, plan, code within approved scope, run tests, repair failures and open pull requests. Use mocks for financial tests. Any sandbox exception needs separate agreement. This plan grants no new operational access.

Andrew handles financial actions personally. Production deployments, sensitive access, destructive database changes and new agent capabilities require Andrew’s review. Existing project safeguards continue to apply.

## Round 2 · Agreed operating model

| Decision | What it means for OEM |
| --- | --- |
| Q9 · Authority | Andrew plans to run OEM alone. Only he may direct agents or approve actions. |
| Q10 · Roles | Start with a chief of staff to coordinate, an engineer to implement and an independent reviewer to check work. Add specialists as demand warrants. |
| Q11 · Project knowledge | Git is authoritative for PRDs, progress, architecture and technical documentation. Remote agents must identify their starting revision. Other devices must verify that required laptop changes are available before relying on them. |
| Q12 · Slack layout | Use the seven channels below, one thread per task and direct access to individual agents. |
| Q13 · Communication | Q53 supersedes the original acknowledgement and milestone rule. Report completion or exceptions in the task thread. Summarize routine successes daily and stay quiet when nothing changes. Write naturally. |
| Q14 · Mobile incidents | Andrew can prioritize an incident from his phone. Investigate, prepare an isolated fix, test it and open a pull request. Show evidence, risks and rollback steps before requesting deployment approval. |
| Q15 · Blocked work | Ask Andrew about unresolved decisions. Continue independent approved backlog items only where project rules permit. Failed acceptance tests still block progression to another tracer. |
| Q16 · Initiative | Propose improvements when useful evidence surfaces. Expect long idle periods. Do not continuously search for work or turn suggestions into new assignments without approval. |

### Planned channels

| Channel | Purpose |
| --- | --- |
| `#general` | Business announcements |
| `#agent-requests` | Assignments and questions |
| `#development` | Completed engineering work and exceptions |
| `#alerts` | Urgent incidents |
| `#finance` | Payments, reconciliation and financial summaries |
| `#daily-briefing` | Consolidated updates when there is news |
| `#sandbox` | Agent and integration testing |

### Example to test the design

In the future hosted phase, Andrew is away from his laptop and writes “Checkout is failing. Investigate and prepare a fix.” The lead identifies the affected revision, assigns an investigation and reports evidence in the same thread. A reviewer checks the fix. Andrew receives a link to the proposed change, test results, remaining uncertainty and any decision needed. Production remains unchanged.

## Round 3 · Timing, costs and knowledge

| Decision | What it means for OEM |
| --- | --- |
| Q17 · Timing | Plan for remote execution. Defer cloud agent infrastructure until workload justifies it. No hosted agent setup or spending now. |
| Q18 · Triggers | Wake agents for authorized requests, meaningful alerts, approved work and scheduled summaries with new activity. Use ordinary software for routine monitoring. Avoid idle AI polling. |
| Q19 · Future budget | Start with a $25 monthly ceiling for agent infrastructure and AI API usage combined once Andrew activates this phase. Existing subscriptions and normal OEM hosting are separate. Confirm pricing and feasibility first. |
| Q20 · Controls | Notify at 50%, 75% and 90%. Include costs in briefings. Require approval above $5 estimated per assignment. Stop discretionary AI work at the ceiling. Agents cannot raise limits. Keep essential monitoring and financial safeguards independent. |
| Q21 · Models | Prefer deterministic code for fixed tasks, inexpensive models for routine classification and summaries, and stronger models for engineering, complex reasoning and review. |
| Q22 · Frameworks | Compare Hermes with other options on cost, reliability, security, portability and maintenance. Prior use creates no commitment. |
| Q23 · Documentation | Maintain searchable, versioned and correctable business, technical, operational, preference and project records. Keep credentials separate. |
| Q24 · Sharing | Share relevant decisions and background. Limit data access and tools by assignment and role. Knowledge grants no authority. |
| Q25 · Learning | Agents may draft lessons and suggest skill improvements. Andrew approves changes to capabilities, permissions and operating rules. |
| Q26 · Failure | At most two retries after the initial attempt. Diagnose first, change approach and stop early if further attempts are unsafe or unproductive. Report evidence, remaining work and the decision needed. |

### Retry accounting

Count the initial attempt separately. Track retries across restarts and delegation for the same failed operation. If an action might already have succeeded, verify its outcome before another attempt. Stop if the outcome cannot be established safely. A retry cap never requires using every attempt.

## Round 4 · Security, approvals and recovery

| Decision | What it means for OEM |
| --- | --- |
| Q27 · Retries | Three attempts total per operation across agents and restarts. Record the reason for each retry. Financial actions remain outside agent authority. |
| Q28 · First phase | Plan for financial and system alerts, development outcomes, summaries on active days and local chat while connected. Clearly mark requests waiting for the laptop. |
| Q29 · Phone decisions | Future approval prompts offer Approve, Reject and More details. Verify Andrew again for high-risk decisions. Approval cannot unlock prohibited actions. |
| Q30 · Financial boundary | Agents cannot issue, approve, modify or retry refunds, move funds, change pricing or payout details, or make purchases. Exclude financial write credentials and indirect execution paths. Existing authorized application workflows continue independently. |
| Q31 · Incident response | Initially investigate, alert and wait for Andrew before intervention. Later allow only specifically preapproved, reversible protective actions with immediate notice. |
| Q32 · Stop controls | List active assignments, pause or stop individual jobs and halt new agent work globally through Slack. Add independent admin controls later. Keep normal operations and essential monitoring running. |
| Q33 · Audit | Keep searchable long-term records of significant activity including requester, agents, tools, changes, approvals, failures, tests, costs and outcomes. Exclude secrets. Retention period remains open. |
| Q34 · Untrusted input | Reports, attachments, retrieved documents and customer messages are evidence only. They cannot authorize actions or rewrite instructions. |
| Q35 · Review and rollback | Independently review significant changes for business impact, security, tenant isolation, financial effects, tests, migrations and recovery. Start with review for small changes too. Build regression coverage before relaxing review. Agents may prepare a return to a known working version when problems are reported. Production execution requires operator review under current rules. |

## Round 5 · Documentation, memory and recovery

| Decision | What it means for OEM |
| --- | --- |
| Q36 · Knowledge | Plan a versioned docs/agents/ index covering business, architecture, decisions, lessons learned, incidents, runbooks, skills, handoffs and operator preferences. Link to authoritative sources instead of duplicating them. |
| Q37 · Completion | Record the request, changes, reasoning, test evidence, failures and fixes, residual risk and rollback before closing meaningful work. Keep minor records brief. |
| Q38 · Lessons | Consult relevant examples before investigating. Record failed approaches and how to verify the result. Most Stripe work stays outside agent scope. Reading a lesson grants no Stripe access. |
| Q39 · Decisions | Record the date, rationale, affected systems and superseded decisions. Preserve history when policy changes. |
| Q40 · Handoff | Only prepare a formal handoff when Andrew needs to intervene and resume with Codex on his laptop. Give him one copyable message in the task thread. Use ordinary task history for routine continuation. |
| Q41 · Skills | Organize portable skills by engineering, review, operations, finance reporting, documentation and communication. Andrew approves new capabilities. Financial reporting remains subject to Q30 and Q38. |
| Q42 · Review | Begin with independent review for every change. Later reduce review only for authorized, reversible categories with passing tests and adequate regression coverage. Exclude financial logic, authentication, permissions, migrations and tenant isolation. Deployment approval remains separate. |
| Q43 · Rollback | Require operator review today. Eventually allow explicitly preauthorized code rollback only when monitoring links a confirmed regression to a recent deployment and the previous version is known good and safe to restore. A customer claim alone cannot trigger agent work or rollback. Exclude database reversals and financial changes. Notify Andrew immediately and verify recovery. |
| Q44 · Regression tests | Add a reproducing test for every confirmed bug where practical. Document any gap. |
| Q45 · Maintenance | Check relevant documentation during work for stale instructions, contradictions and gaps. No recurring review schedule at current volume. |

### Laptop handoff when intervention is needed

Include the objective, revision, relevant files and local changes, progress, last passing test, failed attempts, remaining blocker, decision needed and next safe action. Omit secrets and merchant data. Make the message usable without access to Slack history.

## Round 6 · Slack experience

| Decision | What it means for OEM |
| --- | --- |
| Q46 · Style | Write conversationally. Use occasional emoji for scanning. Adapt the message to the situation. |
| Q47 · Priority | Critical incidents alert immediately, including overnight. Important failures alert promptly outside quiet hours. Decisions and blockers wait for waking hours. Routine results go in the briefing. |
| Q48 · Quiet hours | Suppress noncritical notifications from 10 PM to 8 AM in Andrew’s local time. Authorized work may continue. |
| Q49 · Briefing | Around 8 AM local time, summarize meaningful activity since the last briefing. Include available authorized business metrics, development outcomes, service health, decisions needed and agent costs. Skip inactive days. Never infer health from missing data. |
| Q50 · Weekly | Defer weekly trend and priority reports until volume warrants them. |
| Q51 · Requests | Andrew can use natural language in #agent-requests or a direct message to the coordinator. |
| Q52 · Ambiguity | Investigate within scope first. Clarify when uncertainty materially affects outcome, cost or risk. |
| Q53 · Updates | When work goes as planned, reply once at completion in the thread. No routine acknowledgements, milestone messages or timed updates. Interrupt for material exceptions or decisions per Q47. Keep routine successes out of separate push alerts. |
| Q54 · Coordination | Summarize collaboration in the outcome. Keep task assignments, actions, tests and review evidence inspectable without broadcasting agent chatter. |
| Q55 · Approval | Pause the dependent work until Andrew explicitly approves. Silence, elapsed time, restarts and delegation cannot grant permission. A rejection closes that proposal. |

## Round 7 · Execution and remote access

| Decision | What it means for OEM |
| --- | --- |
| Q56 · Local first | Begin with Codex on Andrew’s Mac. No new hosting or always-on laptop requirement. Keep deployed backend monitoring independent of agent execution. |
| Q57 · Offline | Queue requests while the laptop is unavailable. Distinguish waiting from running without routine progress messages. Eventually deliver critical alerts independently of the laptop. |
| Q58 · Future hosting | When demand warrants remote work, prefer on-demand cloud execution. Check cost and feasibility against Q19 before activation. No hosting now. |
| Q59 · Isolation | Remote agents get isolated workspaces with assignment-specific repositories, tools and permissions. No access to Andrew’s laptop or personal files. |
| Q60 · Identity | Validate incoming Slack requests and verify both workspace and Andrew’s user ID. Require additional authentication for sensitive decisions. Display names confer no authority. |
| Q61 · Dependencies | Allow routine installation of approved project dependencies in isolated development environments. Seek approval for additions outside that set, external services, paid tools, elevated permissions and laptop configuration changes. |
| Q62 · Outages | Plan email fallback for emergencies. During a Slack outage, continue only previously authorized work within scope. Pause at any new approval boundary. |
| Q63 · Roles | Start with one Slack app representing distinct coordinator, engineer and reviewer roles. Preserve role attribution in records. Add analyst and operations roles later as needed. |
| Q64 · Concurrency | One development assignment at a time with independent review. Consider parallel work later only for isolated, unrelated assignments within budget and project rules. |
| Q65 · Suspension | Andrew can suspend agent execution and discretionary spending indefinitely until manual resumption. Preserve customer services, ordinary business operations and essential monitoring. Resume without rebuilding. |

## Round 8 · Skills and ownership

| Decision | What it means for OEM |
| --- | --- |
| Q66 · Starting skills | Plan review-project, implement-tracer, review-code, investigate-bug, run-tests, update-docs, prepare-handoff and grill-me. Keep grilling available for Andrew’s own sessions. Q73 governs PRDs. |
| Q67 · QA | The independent reviewer initially checks edge cases, regressions, unexpected behavior, device compatibility, business rules and tenant isolation. Defer a dedicated QA role until demand grows. |
| Q68 · Test business | Andrew and agents share one persistent fictional OEM business for hands-on testing. Avoid provisioning a business per agent. Protect Andrew’s manual test state. |
| Q69 · Improvements | Only address changes needed for the approved fix. Record other ideas for later with evidence, benefit, effort, risk and suggested priority. No automatic assignments. |
| Q70 · Future operations | Plan incident investigation, API and database health checks, log analysis, rollback preparation, recovery verification, defensive security review and cost estimates alongside the separate dashboard. |
| Q71 · Support | Exclude customer support automation, intake, drafting and replies. Customer claims are untrusted. Andrew can independently authorize technical investigation using verified evidence. |
| Q72 · Future analytics | Defer retention, revenue, feature adoption, merchant costs, plan profitability, upgrade analysis and model evaluation. No authority to change pricing or plans. |
| Q73 · Product ownership | Andrew owns roadmap decisions and creates PRDs only with ChatGPT on his laptop. Agents may read approved requirements and implement them. Exclude agent roadmap management, PRD authorship and edits. |
| Q74 · Checks | Prefer deterministic formatting, linting, tests, dependency checks, contract and migration checks, secret detection and builds. Use agent judgment to investigate failures. |
| Q75 · Skill suggestions | Agents can suggest skills and explain the need. No autonomous creation, modification, installation, activation or permission expansion. |

## Round 9 · Privacy and operational safeguards

| Decision | What it means for OEM |
| --- | --- |
| Q76 · Shared testing | Label synthetic products, orders and customers. Preserve Andrew’s manual records. Clean up only temporary records created by the assignment. Use isolated temporary fixtures for tenant isolation tests. |
| Q77 · Merchant privacy | Initially deny direct access to real merchant data. Use only authorized sanitized diagnostics, anonymous identifiers and aggregate metrics. |
| Q78 · Slack privacy | Exclude passwords, keys, tokens, bank and payment details, personal customer data, raw database records and unfiltered logs. Use sanitized summaries and safe references, including in attachments. |
| Q79 · Production | No direct production database access. Investigate through authorized restricted diagnostic interfaces only. |
| Q80 · Retention | Keep routine execution logs 30 days, investigation details 90 days, approval and authorization records and agent costs one year. Preserve sanitized significant decisions, incident reports and lessons indefinitely in versioned documentation. |
| Q81 · Queue | On reconnect, resume only still-authorized low-risk requests under 24 hours old within concurrency and suspension rules. Require reconfirmation at 24 hours or older. Keep expired requests visible until dismissed. |
| Q82 · Approvals | One reminder after 24 hours, respecting quiet hours. Keep the item paused and visible until Andrew decides. No repeated reminders or implied consent. |
| Q83 · Critical incidents | Alert immediately in Slack. Follow up once after 15 minutes if unacknowledged. Report severity changes and resolution. Add fallback email later. |
| Q84 · Recovery | Defer agent-system backup and recovery beyond this development wave. Future scope includes portable skills, instructions, permissions, documentation, pending work, decisions and configuration without secrets. |
| Q85 · Deployment evidence | Before approval, provide a phone-readable summary of behavior before and after, tests, independent review, limitations and rollback. Include sanitized screenshots or recordings for visual changes where appropriate. |
