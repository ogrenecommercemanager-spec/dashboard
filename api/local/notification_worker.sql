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
