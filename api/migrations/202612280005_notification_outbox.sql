-- The draft outbox remains unchanged. A capture, refund or fulfillment
-- becomes a notification event in the same transaction as its source.
CREATE TABLE notification_outbox (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    business_id uuid NOT NULL,
    order_id uuid NOT NULL,
    kind text NOT NULL CHECK(kind IN ('paid','refunded','shipped','ready_for_pickup','picked_up')),
    source_key text NOT NULL,
    created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    expanded_at timestamptz,
    UNIQUE (business_id,id),
    UNIQUE (business_id,order_id,kind,source_key),
    FOREIGN KEY (business_id,order_id) REFERENCES checkout_orders(business_id,order_id)
);
CREATE INDEX pending_notifications ON notification_outbox(business_id,created_at,id)
    WHERE expanded_at IS NULL;
ALTER TABLE notification_outbox ENABLE ROW LEVEL SECURITY;
ALTER TABLE notification_outbox FORCE ROW LEVEL SECURITY;
CREATE POLICY enqueue_notification ON notification_outbox FOR INSERT
    WITH CHECK(pg_trigger_depth()=1 AND expanded_at IS NULL);

CREATE FUNCTION enqueue_order_notification() RETURNS trigger
LANGUAGE plpgsql SECURITY INVOKER SET search_path=pg_catalog,public AS $$
BEGIN
    IF TG_TABLE_NAME='payment_ledger' THEN
        INSERT INTO public.notification_outbox(business_id,order_id,kind,source_key)
        VALUES (NEW.business_id,NEW.order_id,
            CASE NEW.action WHEN 'capture' THEN 'paid' ELSE 'refunded' END,
            CASE NEW.action WHEN 'capture' THEN NEW.order_id::text ELSE NEW.provider_id END)
        ON CONFLICT DO NOTHING;
    ELSE
        INSERT INTO public.notification_outbox(business_id,order_id,kind,source_key)
        VALUES (NEW.business_id,NEW.order_id,NEW.status,NEW.order_id::text)
        ON CONFLICT DO NOTHING;
    END IF;
    RETURN NULL;
END $$;
CREATE TRIGGER notify_payment AFTER INSERT ON payment_ledger
    FOR EACH ROW WHEN (NEW.action IN ('capture','refund')) EXECUTE FUNCTION enqueue_order_notification();
CREATE TRIGGER notify_fulfillment AFTER INSERT ON fulfillments
    FOR EACH ROW EXECUTE FUNCTION enqueue_order_notification();

-- The delivery UUID is the stable provider key, including across manual repair.
CREATE TABLE notification_deliveries (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    business_id uuid NOT NULL,
    event_id uuid NOT NULL,
    recipient text NOT NULL,
    channel text NOT NULL CHECK(channel IN ('mock_email','mock_push')),
    destination text NOT NULL,
    state text NOT NULL DEFAULT 'pending' CHECK(state IN ('pending','sending','retry','sent','dead_letter','review')),
    attempts integer NOT NULL DEFAULT 0 CHECK(attempts BETWEEN 0 AND 4),
    cycle integer NOT NULL DEFAULT 0 CHECK(cycle>=0),
    due_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    lease uuid,
    deduplicated boolean NOT NULL DEFAULT false,
    reason text NOT NULL DEFAULT 'queued',
    updated_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    UNIQUE(business_id,id),
    UNIQUE(business_id,event_id,recipient,channel,destination),
    FOREIGN KEY(business_id,event_id) REFERENCES notification_outbox(business_id,id),
    CHECK((state='sending')=(lease IS NOT NULL)),
    CHECK(state NOT IN ('pending','retry') OR attempts<4)
);
CREATE INDEX due_deliveries ON notification_deliveries(business_id,due_at,id)
 WHERE state IN ('pending','sending','retry');
ALTER TABLE notification_deliveries ENABLE ROW LEVEL SECURITY;
ALTER TABLE notification_deliveries FORCE ROW LEVEL SECURITY;

CREATE TABLE notification_history (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    business_id uuid NOT NULL,
    delivery_id uuid NOT NULL,
    cycle integer NOT NULL,
    attempt integer NOT NULL,
    state text NOT NULL,
    reason text NOT NULL,
    recorded_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    FOREIGN KEY(business_id,delivery_id) REFERENCES notification_deliveries(business_id,id)
);
CREATE INDEX notification_timeline ON notification_history(business_id,delivery_id,recorded_at);
ALTER TABLE notification_history ENABLE ROW LEVEL SECURITY;
ALTER TABLE notification_history FORCE ROW LEVEL SECURITY;

CREATE FUNCTION record_delivery_history() RETURNS trigger LANGUAGE plpgsql SECURITY INVOKER AS $$
BEGIN
    INSERT INTO public.notification_history(business_id,delivery_id,cycle,attempt,state,reason)
        VALUES(NEW.business_id,NEW.id,NEW.cycle,NEW.attempts,NEW.state,NEW.reason);
    RETURN NULL;
END $$;
CREATE TRIGGER delivery_history AFTER INSERT OR UPDATE OF state ON notification_deliveries
 FOR EACH ROW EXECUTE FUNCTION record_delivery_history();

-- The API has no worker grants. Tenant scope is transaction-local on a separate login.
CREATE FUNCTION notification_scope(scope uuid) RETURNS boolean LANGUAGE sql STABLE AS $$
 SELECT current_user='notification_worker'
 AND scope=nullif(current_setting('app.notification_business',true),'')::uuid
$$;
CREATE POLICY notification_read ON notification_outbox FOR SELECT USING(notification_scope(business_id));
CREATE POLICY notification_expand ON notification_outbox FOR UPDATE USING(notification_scope(business_id));
CREATE POLICY delivery_scope ON notification_deliveries USING(notification_scope(business_id));
CREATE POLICY history_read ON notification_history FOR SELECT USING(notification_scope(business_id));
CREATE POLICY history_append ON notification_history FOR INSERT
 WITH CHECK(notification_scope(business_id) AND pg_trigger_depth()=1);
