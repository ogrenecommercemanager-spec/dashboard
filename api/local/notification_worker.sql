-- Disposable local cluster only. Provision explicitly, separately from the API.
DO $$
BEGIN
 IF NOT EXISTS (SELECT FROM pg_roles WHERE rolname='notification_worker') THEN
   CREATE ROLE notification_worker LOGIN PASSWORD 'local_worker_only' NOSUPERUSER NOBYPASSRLS;
 END IF;
EXCEPTION WHEN duplicate_object OR unique_violation THEN
 IF NOT EXISTS (SELECT FROM pg_roles WHERE rolname='notification_worker'
     AND rolcanlogin AND NOT rolsuper AND NOT rolbypassrls) THEN RAISE; END IF;
END $$;
GRANT SELECT(id,business_id,order_id,kind,created_at,expanded_at), UPDATE(expanded_at)
 ON notification_outbox TO notification_worker;
GRANT SELECT, INSERT(business_id,event_id,recipient,channel,destination),
 UPDATE(state,attempts,cycle,due_at,lease,deduplicated,reason,updated_at)
 ON notification_deliveries TO notification_worker;
GRANT SELECT, INSERT(business_id,delivery_id,cycle,attempt,state,reason)
 ON notification_history TO notification_worker;

-- A durable stand-in for a provider honoring the delivery UUID. No network I/O.
CREATE SCHEMA IF NOT EXISTS notification_lab;
CREATE TABLE IF NOT EXISTS notification_lab.receipts (
    business_id uuid NOT NULL,
    delivery_id uuid PRIMARY KEY,
    accepted_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    FOREIGN KEY(business_id,delivery_id) REFERENCES notification_deliveries(business_id,id)
);
ALTER TABLE notification_lab.receipts ENABLE ROW LEVEL SECURITY;
ALTER TABLE notification_lab.receipts FORCE ROW LEVEL SECURITY;
DO $$ BEGIN
 IF NOT EXISTS(SELECT FROM pg_policy WHERE polrelid='notification_lab.receipts'::regclass
    AND polname='local_receipt') THEN
    CREATE POLICY local_receipt ON notification_lab.receipts USING(notification_scope(business_id));
 END IF;
END $$;
GRANT USAGE ON SCHEMA notification_lab TO notification_worker;
GRANT INSERT(business_id,delivery_id) ON notification_lab.receipts TO notification_worker;

-- Disposable bootstrap-owned projections. Only the scoped worker may read them.
GRANT SELECT(email_expanded_at,product_id,resolved_at), UPDATE(email_expanded_at,resolved_at),
 INSERT(business_id,order_id,product_id,kind,source_key) ON notification_outbox TO notification_worker;

CREATE TABLE IF NOT EXISTS notification_lab.email_settings (
 business_id uuid PRIMARY KEY REFERENCES businesses(id),
 store text NOT NULL CHECK(length(store) BETWEEN 1 AND 100),
 pickup text NOT NULL CHECK(length(pickup) BETWEEN 1 AND 500),
 mailbox text,
 orders boolean NOT NULL DEFAULT false,
 low_stock integer CHECK(low_stock>=0),
 overdue_hours integer CHECK(overdue_hours>0),
 enabled_at timestamptz NOT NULL DEFAULT clock_timestamp()
);
ALTER TABLE notification_lab.email_settings ENABLE ROW LEVEL SECURITY;
ALTER TABLE notification_lab.email_settings FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS email_scope ON notification_lab.email_settings;
CREATE POLICY email_scope ON notification_lab.email_settings FOR SELECT USING(notification_scope(business_id));
GRANT SELECT ON notification_lab.email_settings TO notification_worker;

CREATE OR REPLACE VIEW notification_lab.low_stock WITH (security_barrier=true) AS
 SELECT s.business_id,f.product_id,p.name,
 f.stock-coalesce(q.used,0) AS available
 FROM notification_lab.email_settings s JOIN checkout_offers f USING(business_id)
 JOIN products p ON p.business_id=s.business_id AND p.id=f.product_id
 CROSS JOIN LATERAL (SELECT sum(c.quantity-c.restocked) AS used FROM checkout_orders c
 WHERE c.business_id=s.business_id AND c.product_id=f.product_id AND c.released_at IS NULL) q
 WHERE notification_scope(s.business_id)
 AND f.stock-coalesce(q.used,0)<=s.low_stock;

CREATE OR REPLACE VIEW notification_lab.overdue WITH (security_barrier=true) AS
 SELECT w.business_id,w.order_id FROM fulfillment_work w
 JOIN notification_lab.email_settings s USING(business_id)
 JOIN checkout_orders c USING(business_id,order_id)
 WHERE notification_scope(w.business_id)
 AND w.canceled_at IS NULL AND c.paid_intent IS NOT NULL AND c.shipped IS FALSE
 AND w.queued_at<=now()-make_interval(hours=>s.overdue_hours)
 AND NOT EXISTS(SELECT FROM fulfillments f WHERE f.order_id=w.order_id)
 AND (SELECT sum(amount_minor) FROM payment_ledger l WHERE l.order_id=w.order_id)>0;

CREATE OR REPLACE VIEW notification_lab.mail WITH (security_barrier=true) AS
 SELECT e.business_id,e.id AS event_id,e.order_id,e.kind,s.store,s.pickup,
 r.recipient,r.address,f.tracking,l.amount_minor,a.name,a.available
 FROM notification_outbox e JOIN notification_lab.email_settings s USING(business_id)
 LEFT JOIN notification_contacts c ON c.business_id=e.business_id AND c.order_id=e.order_id
 LEFT JOIN fulfillments f ON f.business_id=e.business_id AND f.order_id=e.order_id AND f.status=e.kind
 LEFT JOIN payment_ledger l ON l.business_id=e.business_id AND l.order_id=e.order_id AND
 ((e.kind='refunded' AND l.action='refund' AND l.provider_id=e.source_key) OR (e.kind='paid' AND l.action='capture'))
 LEFT JOIN notification_lab.low_stock a ON a.business_id=e.business_id AND a.product_id=e.product_id
 CROSS JOIN LATERAL (VALUES
 ('buyer',CASE WHEN e.kind IN ('paid','refunded','shipped','ready_for_pickup','picked_up','canceled') THEN c.email END),
 ('store',CASE WHEN (e.kind='paid' AND s.orders) OR (e.kind='low_stock' AND a.product_id IS NOT NULL)
 OR (e.kind='overdue' AND EXISTS(SELECT FROM notification_lab.overdue o WHERE o.business_id=e.business_id AND o.order_id=e.order_id))
 THEN s.mailbox END)) r(recipient,address)
 WHERE notification_scope(e.business_id) AND e.created_at>=s.enabled_at AND r.address IS NOT NULL
 AND e.resolved_at IS NULL
 AND (e.kind<>'ready_for_pickup' OR (
 NOT EXISTS(SELECT FROM fulfillments done WHERE done.order_id=e.order_id AND done.status='picked_up')
 AND NOT EXISTS(SELECT FROM fulfillment_work w WHERE w.order_id=e.order_id AND w.canceled_at IS NOT NULL)
 AND (SELECT sum(amount_minor) FROM payment_ledger pl WHERE pl.order_id=e.order_id)>0));
GRANT SELECT ON notification_lab.low_stock,notification_lab.overdue,notification_lab.mail TO notification_worker;

GRANT SELECT(push_expanded_at),UPDATE(push_expanded_at) ON notification_outbox TO notification_worker;
CREATE OR REPLACE VIEW notification_lab.push_targets WITH (security_barrier=true) AS
 SELECT e.business_id,e.id AS event_id,d.user_id::text AS recipient,d.id::text AS destination,
 d.simulator,e.kind
 FROM notification_outbox e JOIN notification_devices d USING(business_id)
 JOIN memberships m ON m.business_id=d.business_id AND m.user_id=d.user_id
 JOIN users u ON u.id=d.user_id
 WHERE notification_scope(e.business_id) AND d.revoked_at IS NULL AND u.closed_at IS NULL
 AND e.created_at>=d.changed_at AND m.status='active' AND m.role IN ('owner','admin','employee')
 AND ((d.orders AND e.kind='paid')
 OR (d.fulfillment AND e.kind IN ('shipped','picked_up','ready_for_pickup','canceled'))
 OR (d.fulfillment AND e.kind='overdue' AND EXISTS(SELECT FROM notification_lab.overdue o
 WHERE o.business_id=e.business_id AND o.order_id=e.order_id))
 OR (d.management AND m.role='owner' AND (e.kind='refunded' OR
 (e.kind='low_stock' AND e.resolved_at IS NULL AND EXISTS(SELECT FROM notification_lab.low_stock a
 WHERE a.business_id=e.business_id AND a.product_id=e.product_id)))));
GRANT SELECT ON notification_lab.push_targets TO notification_worker;
