-- Free exceptions are explicitly provisioned outside the merchant API.
CREATE TABLE billing_exemptions (
 business_id uuid PRIMARY KEY REFERENCES businesses(id),
 approved_by uuid NOT NULL REFERENCES users(id),
 reason text NOT NULL CHECK(length(trim(reason))>0),
 granted_at timestamptz NOT NULL DEFAULT clock_timestamp()
);
CREATE TABLE billing_schedules (
 business_id uuid PRIMARY KEY REFERENCES billing_setup(business_id),
 actor_id uuid NOT NULL REFERENCES users(id),
 request_id uuid NOT NULL UNIQUE,
 price_id text NOT NULL CHECK(price_id ~ '^price_[a-zA-Z0-9]+$'),
 first_due bigint NOT NULL,
 monthly_cents integer NOT NULL CHECK(monthly_cents>0),
 subscription_id text UNIQUE CHECK(subscription_id ~ '^sub_[a-zA-Z0-9]+$'),
 requested_at timestamptz NOT NULL DEFAULT clock_timestamp()
);
ALTER TABLE billing_exemptions ENABLE ROW LEVEL SECURITY;
ALTER TABLE billing_exemptions FORCE ROW LEVEL SECURITY;
ALTER TABLE billing_schedules ENABLE ROW LEVEL SECURITY;
ALTER TABLE billing_schedules FORCE ROW LEVEL SECURITY;
CREATE POLICY exemption_read ON billing_exemptions FOR SELECT USING(pricing_side(business_id) IS NOT NULL);
CREATE POLICY schedule_read ON billing_schedules FOR SELECT USING(pricing_side(business_id) IS NOT NULL OR
 EXISTS(SELECT FROM billing_setup b WHERE b.business_id=billing_schedules.business_id
 AND b.customer_id=current_setting('app.invoice_customer',true)));
CREATE POLICY schedule_create ON billing_schedules FOR INSERT WITH CHECK(
 catalog_owner(business_id) AND actor_id=pricing_actor() AND subscription_id IS NULL AND
 NOT EXISTS (SELECT FROM billing_exemptions e WHERE e.business_id=billing_schedules.business_id));
CREATE POLICY schedule_confirm ON billing_schedules FOR UPDATE USING(
 catalog_owner(business_id) AND subscription_id IS NULL)
 WITH CHECK(catalog_owner(business_id) AND subscription_id IS NOT NULL);

ALTER TABLE payment_ledger ADD COLUMN subscription_id text, ADD COLUMN period_start bigint,
 ADD COLUMN paid_at bigint;
CREATE UNIQUE INDEX one_invoice_per_cycle ON payment_ledger(scope,subscription_id,period_start)
 WHERE action='invoice' AND subscription_id IS NOT NULL;
