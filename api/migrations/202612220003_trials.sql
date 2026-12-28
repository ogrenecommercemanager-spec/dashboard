-- Revision 1 comes exclusively from the trusted publication fixture.
CREATE TABLE trial_events (
 business_id uuid REFERENCES businesses(id),
 revision integer CHECK(revision>0),
 actor_id uuid REFERENCES users(id),
 request_id uuid NOT NULL UNIQUE,
 ends_at timestamptz NOT NULL,
 recorded_at timestamptz NOT NULL DEFAULT clock_timestamp(),
 PRIMARY KEY(business_id,revision),
 CHECK ((revision=1)=(actor_id IS NULL)),
 CHECK (ends_at>recorded_at)
);
ALTER TABLE trial_events ENABLE ROW LEVEL SECURITY;
ALTER TABLE trial_events FORCE ROW LEVEL SECURITY;
CREATE POLICY read_trial ON trial_events FOR SELECT USING (pricing_side(business_id) IS NOT NULL);
CREATE POLICY extend_trial ON trial_events FOR INSERT WITH CHECK (
 revision>1 AND actor_id=pricing_actor() AND pricing_side(business_id)='operator'
);
