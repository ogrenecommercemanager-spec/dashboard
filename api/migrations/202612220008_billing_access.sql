-- The first observed failure starts the grace period. Redelivery never resets it.
CREATE TABLE billing_failures (
 business_id uuid NOT NULL REFERENCES billing_schedules(business_id),
 invoice_id text NOT NULL UNIQUE,
 period_start bigint NOT NULL,
 failed_at timestamptz NOT NULL DEFAULT clock_timestamp(),
 PRIMARY KEY (business_id,period_start)
);
CREATE TABLE billing_reviews (
 business_id uuid NOT NULL,
 period_start bigint NOT NULL,
 actor_id uuid NOT NULL REFERENCES users(id),
 action text NOT NULL CHECK(action IN ('extend','close')),
 reason text NOT NULL CHECK(length(trim(reason))>0),
 succession text, obligations text, domains text, retention text,
 reviewed_at timestamptz NOT NULL DEFAULT clock_timestamp(),
 PRIMARY KEY(business_id,period_start,action),
 FOREIGN KEY(business_id,period_start) REFERENCES billing_failures,
 CHECK(action!='close' OR (coalesce(trim(succession),'')<>'' AND coalesce(trim(obligations),'')<>''
 AND coalesce(trim(domains),'')<>'' AND coalesce(trim(retention),'')<>''))
);
CREATE TABLE billing_notices (
 business_id uuid NOT NULL,
 period_start bigint NOT NULL,
 stage text NOT NULL,
 actor_id uuid NOT NULL REFERENCES users(id),
 served_at timestamptz NOT NULL DEFAULT clock_timestamp(),
 PRIMARY KEY(business_id,period_start,stage,actor_id),
 FOREIGN KEY(business_id,period_start) REFERENCES billing_failures
);
ALTER TABLE billing_failures ENABLE ROW LEVEL SECURITY;
ALTER TABLE billing_failures FORCE ROW LEVEL SECURITY;
ALTER TABLE billing_reviews ENABLE ROW LEVEL SECURITY;
ALTER TABLE billing_reviews FORCE ROW LEVEL SECURITY;
ALTER TABLE billing_notices ENABLE ROW LEVEL SECURITY;
ALTER TABLE billing_notices FORCE ROW LEVEL SECURITY;
CREATE POLICY failures_read ON billing_failures FOR SELECT USING (
 catalog_owner(business_id) OR EXISTS(SELECT FROM billing_setup b WHERE b.business_id=billing_failures.business_id
 AND b.customer_id=current_setting('app.invoice_customer',true)));
CREATE POLICY failures_add ON billing_failures FOR INSERT WITH CHECK (
 EXISTS(SELECT FROM billing_setup b JOIN billing_schedules s USING(business_id)
 WHERE b.business_id=billing_failures.business_id AND b.customer_id=current_setting('app.invoice_customer',true)
 AND s.subscription_id IS NOT NULL AND period_start>=s.first_due));
CREATE POLICY reviews_read ON billing_reviews FOR SELECT USING(catalog_owner(business_id));
CREATE POLICY notices_read ON billing_notices FOR SELECT USING(catalog_owner(business_id));
CREATE POLICY notices_add ON billing_notices FOR INSERT WITH CHECK(catalog_owner(business_id) AND actor_id=pricing_actor());

-- Shared by checkout, the owner dashboard and the trusted publication fixture.
-- The oldest unresolved cycle governs. Closure survives subsequent payments.
CREATE FUNCTION billing_access(target uuid) RETURNS TABLE(cycle bigint,stage text)
LANGUAGE sql STABLE SECURITY INVOKER AS $$
 SELECT f.period_start, CASE
 WHEN c.action IS NOT NULL THEN 'closed'
 WHEN e.reviewed_at + interval '168 hours' > statement_timestamp() THEN 'extended'
 WHEN f.failed_at + interval '1440 hours' <= statement_timestamp() THEN 'review'
 WHEN f.failed_at + interval '336 hours' <= statement_timestamp() THEN 'suspended'
 WHEN a.commerce AND f.failed_at + interval '168 hours' <= statement_timestamp() THEN 'checkout_paused'
 ELSE 'grace' END
 FROM billing_failures f
 LEFT JOIN pricing_access a USING(business_id)
 LEFT JOIN billing_reviews c ON c.business_id=f.business_id AND c.period_start=f.period_start AND c.action='close'
 LEFT JOIN billing_reviews e ON e.business_id=f.business_id AND e.period_start=f.period_start AND e.action='extend'
 WHERE f.business_id=target AND (c.action IS NOT NULL OR NOT EXISTS(
 SELECT FROM payment_ledger l WHERE l.business_id=target AND l.action='invoice' AND l.period_start=f.period_start))
 ORDER BY (c.action IS NOT NULL) DESC, f.failed_at,f.period_start LIMIT 1
$$;

