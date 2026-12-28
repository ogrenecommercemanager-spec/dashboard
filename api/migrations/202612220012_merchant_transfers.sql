-- Pricing review alone never grants permission to move OEM funds.
ALTER TABLE pricing_access ADD COLUMN transfer_actor uuid REFERENCES users(id);
CREATE FUNCTION transfer_authorized(target uuid) RETURNS boolean LANGUAGE sql STABLE SECURITY INVOKER AS $$
 SELECT pricing_side(target)='operator' AND EXISTS(
 SELECT FROM pricing_access WHERE business_id=target AND transfer_actor=pricing_actor())
$$;
CREATE POLICY transfer_destination ON stripe_accounts FOR SELECT USING(transfer_authorized(business_id));
CREATE TABLE merchant_transfers(
 business_id uuid NOT NULL REFERENCES businesses(id),
 request_id uuid PRIMARY KEY,
 actor_id uuid NOT NULL REFERENCES users(id),
 destination text NOT NULL REFERENCES stripe_accounts(provider_account_id),
 cents integer NOT NULL CHECK(cents BETWEEN 1 AND 99999999),
 reason text NOT NULL CHECK(length(trim(reason)) BETWEEN 1 AND 240),
 requested_at timestamptz NOT NULL DEFAULT clock_timestamp(),
 provider_id text UNIQUE CHECK(provider_id ~ '^tr_[A-Za-z0-9]+$'),
 confirmed_at timestamptz,
 CHECK((provider_id IS NULL)=(confirmed_at IS NULL))
);
CREATE UNIQUE INDEX one_pending_transfer ON merchant_transfers(business_id) WHERE provider_id IS NULL;
ALTER TABLE merchant_transfers ENABLE ROW LEVEL SECURITY;
ALTER TABLE merchant_transfers FORCE ROW LEVEL SECURITY;
CREATE POLICY transfer_read ON merchant_transfers FOR SELECT USING(pricing_side(business_id) IS NOT NULL);
CREATE POLICY transfer_reserve ON merchant_transfers FOR INSERT WITH CHECK(
 transfer_authorized(business_id) AND actor_id=pricing_actor() AND provider_id IS NULL AND EXISTS(
 SELECT FROM stripe_accounts s WHERE s.business_id=merchant_transfers.business_id AND s.provider_account_id=destination AND s.state='ready'));
CREATE POLICY transfer_confirm ON merchant_transfers FOR UPDATE USING(
 transfer_authorized(business_id) AND actor_id=pricing_actor() AND provider_id IS NULL)
 WITH CHECK(transfer_authorized(business_id) AND provider_id IS NOT NULL);
