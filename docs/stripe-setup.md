# OEM Stripe setup · Morning walkthrough

PRD 04 · TB-04.1 · US sandbox · Last test session December 17, 2026

**Goal:** Sign in with your intended business email, verify you control OEM and its development sandbox, then retire only what you no longer want. If you want a clean start, follow path C. If the only problem is your email, path A preserves your setup.

## Before you click anything

- [ ] Have the intended business inbox, your current inbox, password manager and existing two-step authentication method available. Keep recovery codes private.
- [ ] Open the [Stripe Dashboard](https://dashboard.stripe.com/) yourself. Leave the current working session open. Use a private window for the second login so you can compare the two.
- [ ] Return to this chat and say **“I'm ready for the Stripe walkthrough. Watch the Stripe tab with me, one step at a time. Pause before any deletion or ownership transfer.”** Select or share the tab if prompted. I can check the visible page after each step. Enter passwords and codes yourself. No background monitoring is scheduled.
- [ ] In the account picker, note the parent business name, the last four characters of its account ID if visible, and the sandbox name. Keep those notes private. Check whether the same login also opens other projects.
- [ ] Under the profile menu → **Personal details**, check the login email. Check which user owns OEM in [Team settings](https://dashboard.stripe.com/settings/team). If you cannot tell who owns it, pause before changing access.

## 1. Choose one path

| What you find | What to do |
| --- | --- |
| You own OEM and want to use a different email for this entire login | Follow A. |
| You also use this login for other projects, or the business email already signs into Stripe | Follow B to keep logins separate. |
| You want a completely separate OEM business account and intend to close the original | Follow C, then sections 2–4. |
| You just want to discard test merchants and start testing again | Keep OEM and replace the sandbox in sections 2 and 3. Skip section 4. |
| You entered an email in the fictional merchant’s **Get started with Stripe** form | That was connected merchant onboarding. Leave that merchant alone. Check the platform profile separately. |
| The wrong email appears only in public support or business contact settings | Review that field separately. Changing a login does not establish that public details changed. |
| The address appears only at 127.0.0.1 | This is a disposable local OEM login. No Stripe account change is needed. |

### A · Change the existing login email

1. Select **Personal details** from the profile menu. Edit **Email**, double-check spelling and select **Save**.
2. Complete the identity check offered by Stripe. For current or backup email verification, open the verification link in the same browser as the working session.
3. Open the confirmation message in the new inbox and confirm the change. Check spam if needed.
4. Sign in with the business address in the private window. Confirm the correct OEM account, your owner role and access to two-step verification. If the address is already in use, follow B.
5. Continue to section 2. **Skip account closure.** You’re still using the same OEM business.

If you cannot access the original account or verification goes to someone else, stop and contact [Stripe Support](https://support.stripe.com/contact). Do not send codes to an address you do not control. [Stripe email instructions](https://support.stripe.com/questions/change-the-email-address-associated-with-a-stripe-account)

### B · Move only OEM to a separate login

1. Verify the intended inbox belongs to you and is secure. Use a named, individually controlled business login. An ownership transfer grants substantial access.
2. From the current owner session, select OEM. Open [Team settings](https://dashboard.stripe.com/settings/team). Check whether the intended user is already present.
3. If absent, select **Add member** or **New member**, enter the exact email and scope access to OEM only. For an ownership transfer, follow Stripe’s **Super Administrator** instructions. Review the scope before sending. Accept from the intended inbox and enable two-step authentication.
4. If already present, check the user’s role. Stripe requires Administrator or Super Administrator eligibility. If you only need separate access, stop at the permissions you need and skip transfer.
5. For a permanent move, verify the business login works in a private window. In the original owner session, open the intended member’s **⋯ → Transfer ownership**. Pause to verify the recipient and business. Complete Stripe’s prompts yourself.
6. Verify the new owner role, sandbox and recovery access from the business login. Only then review whether to remove the old user’s OEM access via the team menu. Do not close the retained business or remove access to unrelated projects.

[Stripe team access](https://docs.stripe.com/dashboard/teams) · [Ownership transfer](https://support.stripe.com/questions/change-the-owner-of-a-stripe-account)

### C · Start over with a new business account

1. Keep the old account open. In the private window, go to [Stripe registration](https://dashboard.stripe.com/register) with the intended business email. If it already has a login, sign in instead.
2. Verify the email, secure the login with two-step authentication and store recovery codes privately. Confirm **Personal details** shows the intended address.
3. Check the account picker first. If the desired new business already exists, select it. Otherwise use **New account** under the business login if registration did not already create one. Choose the correct business country and a distinctive name. Using **New account** under your old login alone would keep that login.
4. Record the new account’s name and ID suffix alongside the old one. Assume no settings, keys, customer records or pricing have moved. Complete section 2 before retiring anything. Do not activate live payments for this test.

[Stripe’s multiple-account guide](https://docs.stripe.com/get-started/account/multiple-accounts)

## 2. Verify the destination and set up Connect

- [ ] From the business login, select the correct **parent** account. Choose **Switch to sandbox → Manage sandboxes**. Reuse **OEM sandbox** if appropriate.
- [ ] For a clean environment, select **Switch to sandbox → Create sandbox**. Name it **OEM Development**, turn off **Copy live account to sandbox**, review the options and select **Create sandbox**.
- [ ] Select the destination sandbox. Confirm the sandbox banner, then open **Connect → Connected accounts**. The previous sandbox supported Connect. Verify this one separately.
- [ ] If prompted for the platform model, OEM provides software to independent merchants who sell to their own buyers. The test design uses Stripe-hosted onboarding, full merchant dashboards and direct charges. OEM subscription billing is separate. Stop if the choices would change responsibilities, require live activation or request real bank or tax details for a fictional merchant.
- [ ] Sign back in independently and confirm you can return to this exact sandbox. No merchant registration, live payments, API key creation, subscriptions or price setup is needed this morning.

[Stripe sandbox management](https://docs.stripe.com/sandboxes/dashboard/manage)

## 3. Optional · Permanently delete the old sandbox

**Do this only to remove an entire test environment.** Stripe deletes its test data and removes all team access to that sandbox. The parent account stays open. If you need only one test record removed, ask [Stripe Support](https://support.stripe.com/contact) before deleting the environment.

1. Verify the replacement works. Save any test evidence you need, check with other users and stop integrations targeting the old sandbox. Keep credentials out of exported notes.
2. Select the old parent account → **Switch to sandbox → Manage sandboxes**. Check the exact old name and ID against your notes. Do not select OEM Development if that is the replacement.
3. Open **⋯** beside the old sandbox and select **Delete**. Read the confirmation and check the name again. Only confirm if the entire environment can go. If the option is unavailable, check owner or sandbox administrator access.
4. Refresh the list. Confirm the old sandbox is gone and the replacement still opens. If you kept the parent business, skip section 4.

[Stripe sandbox deletion](https://docs.stripe.com/sandboxes/dashboard/manage#delete-a-sandbox)

## 4. Optional · Permanently close the old Stripe business

**Only for path C. Stripe says closed accounts cannot be reopened.** This closes the selected business. It does not guarantee deletion of your user identity, release of an email address or erasure of all personal data. For those goals, ask [Stripe Support](https://support.stripe.com/contact) first.

1. Verify the new business and sandbox work independently. If the old business has anything beyond the test setup, pause and review its dependencies. A sandbox balance says nothing about the parent’s actual balance.
2. As the old account owner, review outstanding payouts, balances, refunds, disputes, subscriptions, connected merchants, integrations and team access. Resolve obligations first. Stripe requires payout of remaining balances and will not close an account with a negative balance. Do not move funds during this walkthrough.
3. Save required [reports and exports](https://docs.stripe.com/reports) securely. If future refunds or disputes are possible, keep the account open. Closure prevents refunds, payments and dispute responses. Outstanding obligations can remain.
4. Return to the **old parent business** in the account picker. Verify the name, ID suffix and owner again. If IDs are ambiguous, stop. Open **Settings → Business → Account details** and scroll to **Close account**.
5. Pause here for a final review together. If you still want it closed, select **Close account**, read Stripe’s warning, complete the prompts and confirm personally. If the button is absent, check owner access or contact Support.
6. Save confirmation privately. Reopen the Dashboard with the intended business login and verify the replacement and its sandbox. Do not repeat closure on other accounts.

[Stripe’s account closure instructions and consequences](https://support.stripe.com/questions/close-a-stripe-account?locale=en-GB)

## 5. Tell Codex what to reconnect

Copy this into the OEM chat, replacing the bracketed choices. No email address or account ID is needed.

> My Stripe login is [corrected / already correct]. I can access [sandbox name] under the intended OEM business. I [kept / replaced] the sandbox. Resume TB-04.1 using a fresh synthetic merchant. Keep live mode off and leave the earlier accounts untouched.

If prompted, authorize the Stripe CLI only for the selected sandbox. Check the pairing code against the local prompt. Never paste credentials, MFA codes, recovery codes, webhook secrets or onboarding links into chat or Git.

## 6. Resuming the sandbox

**Returning to Maple?** Start with the [December 22 test record](stripe-maple-runbook.md). The replacement merchant already completed onboarding and has a pending bank task. Preserve that fixture. Earlier login advice below applies to the original failed attempt.

### Starting an independent onboarding test

The temporary listener and sandbox-enabled API were stopped. Stopping them does not revoke the Stripe CLI profile. Review old authorizations before reconnecting. Earlier local ports, containers, profiles and links may be gone. See the [tracer record](tb-04-1.md) for commands, database grants, tests and rollback.

- Confirm the CLI profile matches the selected sandbox. Reauthorize if the account or environment changed. Use a separate disposable database for a new sandbox. Never carry over account mappings or signing secrets.
- Start the local Auth emulator, API and owner dashboard. Forward sandbox thin events to the loopback webhook route. Supply the listener’s current signing secret privately. Keep the previous test merchants out of the flow.
- First confirm a supported test login method with Stripe. Then create a disposable business through OEM, click **Connect Stripe**, and confirm the hosted page explicitly says it uses test data. Use [Stripe’s official Connect test fixtures](https://docs.stripe.com/connect/testing?accounts-namespace=v2) only. Do not use real personal information, an actual phone or a real bank account for the fictional merchant.
- Verify that signed events cause the API to retrieve the mapped account. Confirm both card payments and payouts become active, the dashboard reflects readiness, and a subsequent restriction disables payment eligibility. Verify recovery. A redirect or a successful sandbox payment alone is insufficient.
- Recheck duplicate delivery, tenant isolation, staff denial and interrupted onboarding. Save redacted results. Stop the listener and disconnect local credentials when testing ends.

### If Stripe asks for login verification again

Maple Test Studio reached hosted onboarding from the OEM dashboard. Stripe rejected its published test SMS code during **login two-step verification**. The isolated database recorded three restricted events. No real payment was made. The earlier simulated ready and restricted transitions passed, but the actual sandbox has not reached ready. Changing the platform email may fix account access without resolving this separate merchant login step.

### Follow-up for the replacement sandbox

The Full Dashboard test merchant returned active cards and payouts, Stripe as the requirements collector and zero entries in requirements. **Skip trigger payments on this fixture.** The [Accounts v2 verification walkthrough](https://docs.stripe.com/connect/testing-verification?accounts-namespace=v2) requires an existing eventually_due entry for a charge or payout block. The next-requirements trigger advances existing requirements. It does not supply a missing fixture. Recheck eligibility before any future test.

The [Connect test instructions](https://docs.stripe.com/connect/testing?accounts-namespace=v2) specify 000-000 for test SMS prompts. The [Link payment form](https://docs.stripe.com/payments/link/payment-element-link) documents the arbitrary six-digit test codes. Do not assume those codes apply to hosted merchant login security. Keep real authentication enabled.

Ask a human [Stripe Connect support specialist](https://support.stripe.com/contact) from the intended login before retrying. Suggested message follows.

> We use US Accounts v2 with a full Stripe Dashboard and Stripe collecting requirements, fees and losses. In hosted onboarding, the test merchant’s login two-step verification rejected 000-000. Can you confirm a supported way to complete that specific login step using only fictional data? Our enabled sandbox merchant has zero requirements.entries. How can we provision a Full Dashboard sandbox merchant with an eventually_due requirement and then resolve a charge or payout block when Stripe collects requirements? Please provide steps for this configuration rather than a platform-controlled account or Link checkout.

Do not send any credentials or personal information in the support request. If the provider requires a different test configuration, document its differences before treating it as evidence for OEM.
