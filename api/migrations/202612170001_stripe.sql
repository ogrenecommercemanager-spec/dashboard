-- Local sandbox only. Webhook scope is set only after signature verification.
CREATE TABLE stripe_accounts (
 business_id uuid PRIMARY KEY REFERENCES businesses(id),
 provider_account_id text UNIQUE NOT NULL CHECK (provider_account_id ~ '^acct_[a-zA-Z0-9]+$'),
 state text NOT NULL DEFAULT 'pending' CHECK(state IN ('pending','ready','restricted','unknown')),
 checked_at timestamptz,
 request_id uuid NOT NULL
);
CREATE TABLE stripe_events (
 event_id text PRIMARY KEY,
 provider_account_id text NOT NULL REFERENCES stripe_accounts(provider_account_id),
 received_at timestamptz NOT NULL DEFAULT now(),
 request_id uuid NOT NULL,
 result text NOT NULL
);
ALTER TABLE stripe_accounts ENABLE ROW LEVEL SECURITY;
ALTER TABLE stripe_accounts FORCE ROW LEVEL SECURITY;
ALTER TABLE stripe_events ENABLE ROW LEVEL SECURITY;
ALTER TABLE stripe_events FORCE ROW LEVEL SECURITY;

CREATE POLICY owner_read ON stripe_accounts FOR SELECT USING (catalog_owner(business_id));
CREATE POLICY owner_bind ON stripe_accounts FOR INSERT WITH CHECK
 (catalog_owner(business_id) AND state='pending' AND checked_at IS NULL);
CREATE POLICY webhook_read ON stripe_accounts FOR SELECT USING
 (provider_account_id=current_setting('app.stripe_account',true));
CREATE POLICY webhook_refresh ON stripe_accounts FOR UPDATE USING
 (provider_account_id=current_setting('app.stripe_account',true));
CREATE POLICY event_scope ON stripe_events USING
 (provider_account_id=current_setting('app.stripe_account',true));
