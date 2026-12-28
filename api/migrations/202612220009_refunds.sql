CREATE TABLE refund_requests(
 business_id uuid NOT NULL,
 order_id uuid NOT NULL,
 prior integer NOT NULL CHECK(prior>=0),
 amount integer NOT NULL CHECK(amount>0),
 actor_id uuid NOT NULL REFERENCES users(id),
 requested_at timestamptz NOT NULL DEFAULT clock_timestamp(),
 refund_id text UNIQUE,
 fee_id text,
 fee_credit integer NOT NULL CHECK(fee_credit>=0),
 fee_refund_id text UNIQUE,
 PRIMARY KEY(order_id,prior),
 FOREIGN KEY(business_id,order_id) REFERENCES checkout_orders(business_id,order_id),
 CHECK(fee_credit=0 OR fee_id IS NOT NULL),
 CHECK(refund_id IS NULL OR fee_credit=0 OR fee_refund_id IS NOT NULL)
);
CREATE UNIQUE INDEX one_pending_refund ON refund_requests(order_id) WHERE refund_id IS NULL;
ALTER TABLE refund_requests ENABLE ROW LEVEL SECURITY;
ALTER TABLE refund_requests FORCE ROW LEVEL SECURITY;
CREATE POLICY refund_read ON refund_requests FOR SELECT USING(catalog_owner(business_id));
CREATE POLICY refund_create ON refund_requests FOR INSERT WITH CHECK(catalog_owner(business_id) AND actor_id=pricing_actor()
 AND EXISTS(SELECT FROM checkout_orders c WHERE c.order_id=refund_requests.order_id AND c.paid_intent IS NOT NULL
 AND amount<=c.merchandise+c.tax+c.shipping-prior));
CREATE POLICY refund_finish ON refund_requests FOR UPDATE USING(catalog_owner(business_id) AND refund_id IS NULL)
 WITH CHECK(catalog_owner(business_id) AND refund_id IS NOT NULL);
