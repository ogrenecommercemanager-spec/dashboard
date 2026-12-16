-- Old binaries set only app.subject. Never infer a Firebase provider from a UID.
CREATE FUNCTION identity_provider() RETURNS text LANGUAGE sql STABLE AS $$
 SELECT coalesce(nullif(current_setting('app.provider', true), ''), 'local')
$$;
ALTER POLICY own_identity ON users USING (
 auth_provider = identity_provider() AND provider_subject = nullif(current_setting('app.subject',true),'')
);
CREATE POLICY register_self ON users FOR INSERT WITH CHECK (
 auth_provider = identity_provider() AND auth_provider IN ('firebase','firebase-emulator')
 AND provider_subject = nullif(current_setting('app.subject',true),'')
);

ALTER TABLE businesses ADD COLUMN created_by uuid REFERENCES users(id),
 ADD COLUMN creation_key uuid, ADD UNIQUE(created_by,creation_key),
 ADD CHECK ((created_by IS NULL) = (creation_key IS NULL) AND (NOT local_demo OR created_by IS NULL));
CREATE POLICY owner_create ON businesses FOR INSERT WITH CHECK (
 NOT local_demo AND creation_key IS NOT NULL AND id = nullif(current_setting('app.business_id',true),'')::uuid
 AND EXISTS (SELECT FROM users WHERE users.id=created_by AND auth_provider IN ('firebase','firebase-emulator'))
);
CREATE POLICY list_owned ON businesses FOR SELECT USING (
 identity_provider() IN ('firebase','firebase-emulator')
 AND EXISTS (SELECT FROM memberships m WHERE m.business_id=businesses.id AND m.status='active' AND m.role='owner')
);

-- Only an actual new row can bootstrap membership. Replays never restore revoked access.
CREATE FUNCTION bootstrap_owner() RETURNS trigger LANGUAGE plpgsql SECURITY INVOKER
 SET search_path=pg_catalog,public AS $$
BEGIN
 INSERT INTO public.memberships(id,user_id,business_id,role,status)
 VALUES(gen_random_uuid(),NEW.created_by,NEW.id,'owner','active');
 RETURN NEW;
END $$;
CREATE TRIGGER initial_owner AFTER INSERT ON businesses FOR EACH ROW
 WHEN (NEW.created_by IS NOT NULL) EXECUTE FUNCTION bootstrap_owner();
CREATE POLICY initial_owner ON memberships FOR INSERT WITH CHECK (
 pg_trigger_depth()=1 AND role='owner' AND status='active'
 AND business_id=nullif(current_setting('app.business_id',true),'')::uuid
 AND EXISTS (SELECT FROM users WHERE users.id=user_id AND auth_provider IN ('firebase','firebase-emulator'))
);

ALTER TABLE audit_events ALTER COLUMN product_id DROP NOT NULL,
 DROP CONSTRAINT audit_events_action_check,
 ADD CONSTRAINT valid_audit_target CHECK (
 (action='business.created' AND product_id IS NULL)
 OR (action IN ('product.created','product.updated') AND product_id IS NOT NULL)
 );
