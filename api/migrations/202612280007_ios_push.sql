-- Explicit simulator pairing by the local operator. Clients can only edit preferences.
CREATE TABLE notification_devices (
 id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
 business_id uuid NOT NULL REFERENCES businesses(id),
 user_id uuid NOT NULL REFERENCES users(id),
 simulator uuid NOT NULL,
 orders boolean NOT NULL DEFAULT false,
 fulfillment boolean NOT NULL DEFAULT false,
 management boolean NOT NULL DEFAULT false,
 changed_at timestamptz NOT NULL DEFAULT clock_timestamp(),
 revoked_at timestamptz
);
CREATE UNIQUE INDEX current_simulator ON notification_devices(simulator) WHERE revoked_at IS NULL;
ALTER TABLE notification_devices ENABLE ROW LEVEL SECURITY;
ALTER TABLE notification_devices FORCE ROW LEVEL SECURITY;
CREATE POLICY own_pairing ON notification_devices USING (
 revoked_at IS NULL AND fulfillment_member(business_id) AND user_id=pricing_actor()
);
CREATE FUNCTION change_push_preferences() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
 IF (NEW.orders,NEW.fulfillment,NEW.management,NEW.revoked_at) IS DISTINCT FROM
    (OLD.orders,OLD.fulfillment,OLD.management,OLD.revoked_at) THEN
   NEW.changed_at:=clock_timestamp();
 END IF;
 RETURN NEW;
END $$;
CREATE TRIGGER device_preferences BEFORE UPDATE ON notification_devices
 FOR EACH ROW EXECUTE FUNCTION change_push_preferences();

ALTER TABLE notification_outbox ADD COLUMN push_expanded_at timestamptz;
CREATE INDEX push_pending ON notification_outbox(business_id,created_at,id)
 WHERE push_expanded_at IS NULL;
ALTER TABLE notification_deliveries DROP CONSTRAINT notification_deliveries_channel_check,
 ADD CHECK(channel IN ('mock_email','mock_push','email','ios'));
ALTER TABLE notification_deliveries DROP CONSTRAINT notification_deliveries_state_check,
 ADD CHECK(state IN ('pending','sending','retry','sent','dead_letter','review','suppressed'));
