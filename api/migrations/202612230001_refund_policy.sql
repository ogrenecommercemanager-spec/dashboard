-- Existing orders have no reliable shipping history. Require owner classification.
ALTER TABLE checkout_orders
 ADD COLUMN shipped boolean,
 ADD COLUMN restocked integer NOT NULL DEFAULT 0 CHECK(restocked BETWEEN 0 AND quantity);
ALTER TABLE checkout_orders ALTER COLUMN shipped SET DEFAULT false;
ALTER TABLE refund_requests ADD COLUMN units integer NOT NULL DEFAULT 0 CHECK(units>=0);
ALTER TABLE fulfillment_work ADD COLUMN canceled_at timestamptz;
CREATE POLICY owner_inventory ON checkout_orders FOR UPDATE
 USING(catalog_owner(business_id) AND paid_intent IS NOT NULL)
 WITH CHECK(catalog_owner(business_id) AND paid_intent IS NOT NULL);
CREATE POLICY refund_inventory ON checkout_orders FOR UPDATE
 USING(account=current_setting('app.checkout_account',true) AND paid_intent IS NOT NULL)
 WITH CHECK(account=current_setting('app.checkout_account',true) AND paid_intent IS NOT NULL);
CREATE POLICY cancel_fulfillment ON fulfillment_work FOR UPDATE
 USING(canceled_at IS NULL AND EXISTS(SELECT FROM checkout_orders c WHERE c.order_id=fulfillment_work.order_id))
 WITH CHECK(canceled_at IS NOT NULL);

-- Inventory updates cannot rewrite the payment binding or reopen a shipment.
CREATE FUNCTION guard_paid_inventory() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
 IF OLD.paid_intent IS NOT NULL AND (
   (NEW.session_id,NEW.paid_intent,NEW.event_id,NEW.released_at)
    IS DISTINCT FROM (OLD.session_id,OLD.paid_intent,OLD.event_id,OLD.released_at)
   OR NEW.restocked < OLD.restocked OR (OLD.shipped IS TRUE AND NEW.shipped IS NOT TRUE)
 ) THEN RAISE EXCEPTION 'Invalid paid order update'; END IF;
 RETURN NEW;
END $$;
CREATE TRIGGER paid_inventory_guard BEFORE UPDATE ON checkout_orders
 FOR EACH ROW EXECUTE FUNCTION guard_paid_inventory();
