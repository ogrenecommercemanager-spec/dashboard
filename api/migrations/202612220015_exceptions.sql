CREATE TABLE payment_exceptions(
 business_id uuid NOT NULL REFERENCES businesses(id),
 account text NOT NULL REFERENCES stripe_accounts(provider_account_id),
 reference text NOT NULL, kind text NOT NULL CHECK(kind IN ('payout','funds','disconnect','open','won','lost')),
 order_id uuid, amount integer NOT NULL DEFAULT 0 CHECK(amount>=0),
 fee_id text, credit integer NOT NULL DEFAULT 0 CHECK(credit>=0),
 fee_refund text UNIQUE,
 observed_at timestamptz NOT NULL DEFAULT clock_timestamp(),
 cleared_at timestamptz,
 PRIMARY KEY(account,reference,kind),
 FOREIGN KEY(business_id,order_id) REFERENCES checkout_orders(business_id,order_id),
 CHECK(credit=0 OR (kind='lost' AND fee_id IS NOT NULL))
);
ALTER TABLE payment_exceptions ENABLE ROW LEVEL SECURITY;
ALTER TABLE payment_exceptions FORCE ROW LEVEL SECURITY;
CREATE POLICY exception_read ON payment_exceptions FOR SELECT USING(
 pricing_side(business_id) IS NOT NULL OR account=current_setting('app.checkout_account',true));
CREATE POLICY exception_add ON payment_exceptions FOR INSERT WITH CHECK(
 account=current_setting('app.checkout_account',true)
 AND EXISTS(SELECT FROM stripe_accounts s WHERE s.business_id=payment_exceptions.business_id AND s.provider_account_id=account));
CREATE POLICY exception_credit ON payment_exceptions FOR UPDATE USING(
 account=current_setting('app.checkout_account',true) AND kind='lost' AND fee_refund IS NULL)
 WITH CHECK(account=current_setting('app.checkout_account',true) AND fee_refund IS NOT NULL);
CREATE POLICY exception_account ON stripe_accounts FOR SELECT USING(
 provider_account_id=current_setting('app.checkout_account',true) OR pricing_side(business_id)='operator');
CREATE POLICY pending_refund_check ON refund_requests FOR SELECT USING(EXISTS(
 SELECT FROM checkout_orders c WHERE c.order_id=refund_requests.order_id AND c.account=current_setting('app.checkout_account',true)));
CREATE FUNCTION payout_hold(target uuid) RETURNS boolean LANGUAGE sql STABLE SECURITY INVOKER AS $$
 SELECT EXISTS(SELECT FROM payment_exceptions WHERE business_id=target AND kind IN ('payout','funds','disconnect') AND cleared_at IS NULL)
$$;
