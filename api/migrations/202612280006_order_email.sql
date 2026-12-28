-- Capture the buyer only once, on verified payment. No general API read grant.
CREATE TABLE notification_contacts (
 business_id uuid NOT NULL, order_id uuid PRIMARY KEY, email text NOT NULL,
 FOREIGN KEY(business_id,order_id) REFERENCES checkout_orders(business_id,order_id)
);
ALTER TABLE notification_contacts ENABLE ROW LEVEL SECURITY;
ALTER TABLE notification_contacts FORCE ROW LEVEL SECURITY;
CREATE POLICY capture_contact ON notification_contacts FOR INSERT WITH CHECK (
 EXISTS(SELECT FROM checkout_orders c WHERE c.business_id=notification_contacts.business_id
  AND c.order_id=notification_contacts.order_id AND c.account=current_setting('app.checkout_account',true) AND c.paid_intent IS NOT NULL)
);

ALTER TABLE notification_outbox DROP CONSTRAINT notification_outbox_kind_check,
 ADD COLUMN email_expanded_at timestamptz,
 ADD COLUMN product_id uuid,
 ADD COLUMN resolved_at timestamptz,
 ALTER COLUMN order_id DROP NOT NULL,
 ADD FOREIGN KEY(business_id,product_id) REFERENCES checkout_offers(business_id,product_id),
 ADD CHECK ((kind='low_stock' AND order_id IS NULL AND product_id IS NOT NULL) OR
 (kind IN ('paid','refunded','canceled','shipped','ready_for_pickup','picked_up','overdue')
 AND order_id IS NOT NULL AND product_id IS NULL));
CREATE UNIQUE INDEX one_stock_warning ON notification_outbox(business_id,product_id)
 WHERE kind='low_stock' AND resolved_at IS NULL;
CREATE INDEX email_pending ON notification_outbox(business_id,created_at,id)
 WHERE email_expanded_at IS NULL;
CREATE POLICY generate_alert ON notification_outbox FOR INSERT WITH CHECK (
 notification_scope(business_id) AND kind IN ('low_stock','overdue')
);

CREATE FUNCTION enqueue_cancellation() RETURNS trigger LANGUAGE plpgsql SECURITY INVOKER
 SET search_path=pg_catalog,public AS $$
BEGIN
 INSERT INTO public.notification_outbox(business_id,order_id,kind,source_key)
 VALUES(NEW.business_id,NEW.order_id,'canceled',NEW.order_id::text) ON CONFLICT DO NOTHING;
 RETURN NULL;
END $$;
CREATE TRIGGER notify_canceled AFTER INSERT OR UPDATE OF canceled_at ON fulfillment_work
 FOR EACH ROW WHEN (NEW.canceled_at IS NOT NULL) EXECUTE FUNCTION enqueue_cancellation();

ALTER TABLE notification_deliveries DROP CONSTRAINT notification_deliveries_channel_check,
 ADD CHECK(channel IN ('mock_email','mock_push','email'));
