-- Provisioned outside the application. Missing configuration means monthly only.
CREATE TABLE pricing_access (
 business_id uuid PRIMARY KEY REFERENCES businesses(id),
 operator_id uuid REFERENCES users(id),
 commerce boolean NOT NULL DEFAULT false
);
ALTER TABLE pricing_access ENABLE ROW LEVEL SECURITY;
ALTER TABLE pricing_access FORCE ROW LEVEL SECURITY;
CREATE FUNCTION pricing_actor() RETURNS uuid LANGUAGE sql STABLE SECURITY INVOKER AS $$
 SELECT id FROM users WHERE auth_provider=identity_provider()
 AND provider_subject=current_setting('app.subject',true) AND closed_at IS NULL
$$;
CREATE POLICY scoped_review ON pricing_access FOR SELECT USING (
 business_id=nullif(current_setting('app.business_id',true),'')::uuid
 AND (catalog_owner(business_id) OR (operator_id=pricing_actor()
 AND NOT EXISTS (SELECT FROM memberships m WHERE m.business_id=pricing_access.business_id
 AND m.user_id=pricing_actor() AND m.status='active')))
);
CREATE FUNCTION pricing_side(scope uuid) RETURNS text LANGUAGE sql STABLE SECURITY INVOKER AS $$
 SELECT CASE WHEN catalog_owner(scope) THEN 'owner'
 WHEN EXISTS(SELECT FROM pricing_access WHERE business_id=scope AND operator_id=pricing_actor())
 THEN 'operator' END
$$;

-- Revision n refers to n-1 within this business. Preset v1 amounts are frozen.
CREATE TABLE pricing_events (
 business_id uuid REFERENCES businesses(id),
 revision integer CHECK(revision>0),
 actor_id uuid NOT NULL REFERENCES users(id),
 side text NOT NULL CHECK(side IN ('owner','operator')),
 action text NOT NULL CHECK(action IN ('request','counter','accept','decline')),
 plan text NOT NULL CHECK(plan IN ('monthly','sales','hybrid')),
 monthly_cents integer GENERATED ALWAYS AS (CASE WHEN plan='sales' THEN 0 ELSE 1000 END) STORED,
 sales_bps integer GENERATED ALWAYS AS (CASE WHEN plan='monthly' THEN 0 ELSE 10 END) STORED,
 created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
 request_id uuid NOT NULL,
 PRIMARY KEY(business_id,revision)
);
ALTER TABLE pricing_events ENABLE ROW LEVEL SECURITY;
ALTER TABLE pricing_events FORCE ROW LEVEL SECURITY;
CREATE POLICY review_history ON pricing_events FOR SELECT USING (pricing_side(business_id) IS NOT NULL);
CREATE POLICY record_decision ON pricing_events FOR INSERT WITH CHECK (
 actor_id=pricing_actor() AND side=pricing_side(business_id)
 AND (action='decline' OR plan='monthly' OR EXISTS
 (SELECT FROM pricing_access p WHERE p.business_id=pricing_events.business_id AND p.commerce))
);
