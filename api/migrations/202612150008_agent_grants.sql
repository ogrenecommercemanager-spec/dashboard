-- Existing commerce policies and grants are unchanged. The dedicated agent
-- context has no user subject or human membership visibility.
CREATE FUNCTION agent_context(scope uuid) RETURNS boolean LANGUAGE sql STABLE AS $$
 SELECT identity_provider()='agent'
 AND scope=nullif(current_setting('app.business_id',true),'')::uuid
$$;
CREATE TABLE agent_controls(
 business_id uuid PRIMARY KEY REFERENCES businesses(id),
 mode text NOT NULL CHECK(mode IN ('enabled','paused'))
);
ALTER TABLE agent_controls ENABLE ROW LEVEL SECURITY;
ALTER TABLE agent_controls FORCE ROW LEVEL SECURITY;
CREATE POLICY owner_controls ON agent_controls USING (staff_role(business_id,'{owner}'))
 WITH CHECK (staff_role(business_id,'{owner}'));
CREATE POLICY check_pause ON agent_controls FOR SELECT USING (agent_context(business_id));

-- The database propagates loss of the delegator's role or membership into
-- the credential row. Agents never need SELECT access to owner memberships.
ALTER TABLE memberships ADD CONSTRAINT grant_source
 UNIQUE(business_id,id,user_id,role,status);
CREATE TABLE delegated_agent_grants(
 id uuid PRIMARY KEY,
 business_id uuid NOT NULL REFERENCES agent_controls(business_id),
 product_id uuid NOT NULL,
 membership_id uuid NOT NULL,
 granted_by uuid NOT NULL REFERENCES users(id),
 source_role text NOT NULL DEFAULT 'owner',
 source_status text NOT NULL DEFAULT 'active',
 token_hash bytea NOT NULL UNIQUE CHECK(octet_length(token_hash)=32),
 scope text NOT NULL DEFAULT 'description.draft' CHECK(scope='description.draft'),
 created_at timestamptz NOT NULL DEFAULT statement_timestamp(),
 expires_at timestamptz NOT NULL DEFAULT statement_timestamp()+interval '15 minutes',
 revoked_at timestamptz,
 UNIQUE(business_id,id,product_id),
 FOREIGN KEY(business_id,membership_id,granted_by,source_role,source_status)
 REFERENCES memberships(business_id,id,user_id,role,status) ON UPDATE CASCADE,
 FOREIGN KEY(business_id,product_id) REFERENCES products(business_id,id)
);
CREATE INDEX grants_recent ON delegated_agent_grants(business_id,created_at DESC);
ALTER TABLE delegated_agent_grants ENABLE ROW LEVEL SECURITY;
ALTER TABLE delegated_agent_grants FORCE ROW LEVEL SECURITY;
CREATE POLICY owner_grants ON delegated_agent_grants FOR SELECT USING (staff_role(business_id,'{owner}'));
CREATE POLICY owner_delegate ON delegated_agent_grants FOR INSERT WITH CHECK (
 staff_role(business_id,'{owner}') AND source_role='owner' AND source_status='active'
 AND EXISTS(SELECT FROM users WHERE id=granted_by)
 AND EXISTS(SELECT FROM agent_controls c WHERE c.business_id=delegated_agent_grants.business_id AND c.mode='enabled')
);
CREATE POLICY owner_revoke ON delegated_agent_grants FOR UPDATE USING (
 staff_role(business_id,'{owner}') AND revoked_at IS NULL
) WITH CHECK (staff_role(business_id,'{owner}') AND revoked_at IS NOT NULL);
CREATE FUNCTION invalidate_delegation() RETURNS trigger LANGUAGE plpgsql SECURITY INVOKER AS $$
BEGIN
 NEW.revoked_at=coalesce(OLD.revoked_at,statement_timestamp());
 RETURN NEW;
END $$;
CREATE TRIGGER lost_authority BEFORE UPDATE OF source_role,source_status ON delegated_agent_grants
 FOR EACH ROW WHEN (NEW.source_role<>'owner' OR NEW.source_status<>'active')
 EXECUTE FUNCTION invalidate_delegation();
CREATE POLICY agent_credential ON delegated_agent_grants FOR SELECT USING (
 agent_context(business_id) AND token_hash=decode(current_setting('app.agent_digest',true),'hex')
 AND source_role='owner' AND source_status='active' AND scope='description.draft'
 AND revoked_at IS NULL AND expires_at>clock_timestamp()
);

-- Immutable saved drafts double as activity records. Unique slots cap each
-- grant at three saves even if concurrent clients race.
CREATE TABLE agent_events(
 id uuid PRIMARY KEY,
 business_id uuid NOT NULL REFERENCES businesses(id),
 actor_id uuid NOT NULL REFERENCES users(id),
 grant_id uuid,
 product_id uuid,
 request_id uuid NOT NULL UNIQUE,
 action text NOT NULL,
 description text,
 slot integer,
 created_at timestamptz NOT NULL DEFAULT statement_timestamp(),
 FOREIGN KEY(business_id,grant_id,product_id) REFERENCES delegated_agent_grants(business_id,id,product_id),
 UNIQUE(grant_id,slot),
 CHECK((action IN ('enabled','paused') AND grant_id IS NULL AND product_id IS NULL)
 OR (action IN ('granted','revoked','draft.saved') AND grant_id IS NOT NULL AND product_id IS NOT NULL)),
 CHECK((action='draft.saved' AND description IS NOT NULL AND length(btrim(description)) BETWEEN 1 AND 1000
        AND slot IS NOT NULL AND slot BETWEEN 1 AND 3)
 OR (action<>'draft.saved' AND description IS NULL AND slot IS NULL))
);
CREATE INDEX agent_activity ON agent_events(business_id,created_at DESC);
ALTER TABLE agent_events ENABLE ROW LEVEL SECURITY;
ALTER TABLE agent_events FORCE ROW LEVEL SECURITY;
CREATE POLICY owner_activity ON agent_events FOR SELECT USING (staff_role(business_id,'{owner}'));
CREATE POLICY owner_activity_append ON agent_events FOR INSERT WITH CHECK (
 action<>'draft.saved' AND staff_role(business_id,'{owner}') AND EXISTS(SELECT FROM users WHERE id=actor_id)
);
CREATE POLICY agent_own_drafts ON agent_events FOR SELECT USING (
 agent_context(business_id) AND action='draft.saved' AND EXISTS (
 SELECT FROM delegated_agent_grants g WHERE g.id=grant_id AND g.business_id=agent_events.business_id)
);
CREATE POLICY save_description ON agent_events FOR INSERT WITH CHECK (
 action='draft.saved' AND agent_context(business_id) AND EXISTS (
 SELECT FROM delegated_agent_grants g JOIN agent_controls c ON c.business_id=g.business_id
 WHERE g.id=agent_events.grant_id AND g.granted_by=agent_events.actor_id
 AND g.business_id=agent_events.business_id AND g.product_id=agent_events.product_id
 AND c.mode='enabled')
);
