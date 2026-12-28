-- Fulfillment is queued once per paid order. Shipping belongs to PRD 05.
CREATE TABLE fulfillment_work (
 business_id uuid NOT NULL, order_id uuid PRIMARY KEY,
 queued_at timestamptz NOT NULL DEFAULT clock_timestamp(),
 FOREIGN KEY(business_id,order_id) REFERENCES checkout_orders(business_id,order_id)
);
ALTER TABLE fulfillment_work ENABLE ROW LEVEL SECURITY;
ALTER TABLE fulfillment_work FORCE ROW LEVEL SECURITY;
CREATE POLICY fulfillment_read ON fulfillment_work FOR SELECT USING(EXISTS(
 SELECT FROM checkout_orders c WHERE c.order_id=fulfillment_work.order_id));
CREATE POLICY fulfillment_queue ON fulfillment_work FOR INSERT WITH CHECK(EXISTS(
 SELECT FROM checkout_orders c WHERE c.order_id=fulfillment_work.order_id
 AND c.paid_intent IS NOT NULL AND c.account=current_setting('app.checkout_account',true)));
CREATE POLICY reconciliation_reviews ON billing_reviews FOR SELECT USING(EXISTS(
 SELECT FROM billing_setup b WHERE b.business_id=billing_reviews.business_id
 AND b.customer_id=current_setting('app.invoice_customer',true)));
