-- Restrict staff privileges to authenticated business contexts. Existing demo
-- credentials keep the original owner-only behavior.
CREATE FUNCTION staff_role(scope uuid, roles text[]) RETURNS boolean
LANGUAGE sql STABLE SECURITY INVOKER AS $$
 SELECT identity_provider() IN ('firebase','firebase-emulator')
    AND scope = nullif(current_setting('app.business_id',true),'')::uuid
    AND EXISTS (SELECT FROM memberships m WHERE m.business_id=scope
                AND m.status='active' AND m.role=ANY(roles))
$$;
CREATE POLICY staff_business ON businesses FOR SELECT USING (
 identity_provider() IN ('firebase','firebase-emulator') AND
 EXISTS (SELECT FROM memberships m WHERE m.business_id=businesses.id
         AND m.role IN ('employee','admin') AND m.status='active')
);
CREATE POLICY staff_catalog ON products FOR SELECT USING (staff_role(business_id,'{employee,admin}'));
CREATE POLICY staff_create ON products FOR INSERT WITH CHECK (
 staff_role(business_id,'{employee,admin}') AND unit_price_minor IS NULL AND currency IS NULL
);
CREATE POLICY staff_edit ON products FOR UPDATE USING (staff_role(business_id,'{employee,admin}'))
 WITH CHECK (staff_role(business_id,'{employee,admin}'));
-- RLS compares rows individually. Enforce immutable financial fields for staff.
CREATE FUNCTION check_price_owner() RETURNS trigger LANGUAGE plpgsql SECURITY INVOKER AS $$
BEGIN
 IF row_security_active('public.products') AND NOT coalesce(catalog_owner(OLD.business_id),false)
    AND (NEW.unit_price_minor,NEW.currency) IS DISTINCT FROM (OLD.unit_price_minor,OLD.currency)
 THEN RAISE EXCEPTION 'price requires owner' USING ERRCODE='42501'; END IF;
 RETURN NEW;
END $$;
CREATE TRIGGER protect_price BEFORE UPDATE OF unit_price_minor,currency ON products
 FOR EACH ROW EXECUTE FUNCTION check_price_owner();

CREATE POLICY admin_drafts ON orders USING (
 staff_role(business_id,'{admin}') AND EXISTS (SELECT FROM users WHERE id=orders.actor_id)
);
CREATE POLICY admin_outbox ON outbox_events USING (
 staff_role(business_id,'{admin}') AND EXISTS (SELECT FROM orders WHERE id=outbox_events.order_id)
);
CREATE POLICY admin_lines ON order_items FOR SELECT USING (
 staff_role(business_id,'{admin}') AND EXISTS (SELECT FROM orders WHERE id=order_items.order_id)
);
CREATE POLICY admin_snapshot ON order_items FOR INSERT WITH CHECK (
 staff_role(business_id,'{admin}') AND EXISTS (SELECT FROM orders WHERE id=order_items.order_id)
 AND NOT EXISTS (SELECT FROM outbox_events WHERE order_id=order_items.order_id)
);

CREATE TABLE invitations (
 id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
 business_id uuid NOT NULL REFERENCES businesses(id),
 invited_by uuid NOT NULL REFERENCES users(id),
 email text NOT NULL CHECK (email=lower(email) AND length(email) BETWEEN 3 AND 254),
 role text NOT NULL CHECK(role IN ('admin','employee')),
 code_hash bytea NOT NULL UNIQUE,
 created_at timestamptz NOT NULL DEFAULT now(),
 expires_at timestamptz NOT NULL DEFAULT now()+interval '24 hours',
 accepted_at timestamptz,
 accepted_by uuid REFERENCES users(id),
 CHECK((accepted_at IS NULL)=(accepted_by IS NULL)),
 CHECK (accepted_by IS DISTINCT FROM invited_by),
 UNIQUE(business_id,id)
);
CREATE INDEX invitations_business_time ON invitations(business_id,created_at DESC);
ALTER TABLE invitations ENABLE ROW LEVEL SECURITY;
ALTER TABLE invitations FORCE ROW LEVEL SECURITY;
CREATE POLICY issue ON invitations FOR INSERT WITH CHECK (
 (staff_role(business_id,'{owner}') OR (role='employee' AND staff_role(business_id,'{admin}')))
 AND EXISTS(SELECT FROM users WHERE id=invited_by) AND accepted_at IS NULL
);
CREATE FUNCTION recipient_matches(recipient text, digest bytea) RETURNS boolean
LANGUAGE sql STABLE AS $$
 SELECT identity_provider() IN ('firebase','firebase-emulator')
 AND recipient=nullif(current_setting('app.verified_email',true),'')
 AND digest=sha256(convert_to(nullif(current_setting('app.invitation',true),''),'UTF8'))
$$;
CREATE POLICY invitation_visible ON invitations FOR SELECT USING (
 staff_role(business_id,'{owner,admin}') OR recipient_matches(email,code_hash)
);
CREATE POLICY accept_once ON invitations FOR UPDATE USING (
 recipient_matches(email,code_hash) AND accepted_at IS NULL AND expires_at>statement_timestamp()
) WITH CHECK (
 recipient_matches(email,code_hash) AND accepted_at IS NOT NULL
 AND accepted_at < expires_at AND EXISTS (SELECT FROM users WHERE id=accepted_by)
);
CREATE FUNCTION enroll_staff() RETURNS trigger LANGUAGE plpgsql SECURITY INVOKER
 SET search_path=pg_catalog,public AS $$
BEGIN
 INSERT INTO public.memberships(id,user_id,business_id,role,status)
 VALUES(gen_random_uuid(),NEW.accepted_by,NEW.business_id,NEW.role,'active');
 RETURN NEW;
END $$;
CREATE TRIGGER enroll_once AFTER UPDATE OF accepted_at ON invitations
 FOR EACH ROW EXECUTE FUNCTION enroll_staff();
CREATE POLICY invitation_member ON memberships FOR INSERT WITH CHECK (
 pg_trigger_depth()=1 AND status='active' AND role IN ('admin','employee')
 AND EXISTS (SELECT FROM users WHERE users.id=user_id)
 AND EXISTS (SELECT FROM invitations i WHERE i.business_id=memberships.business_id
             AND i.accepted_by=memberships.user_id AND i.role=memberships.role
             AND recipient_matches(i.email,i.code_hash))
);

ALTER TABLE audit_events ADD COLUMN invitation_id uuid,
 ADD FOREIGN KEY(business_id,invitation_id) REFERENCES invitations(business_id,id),
 DROP CONSTRAINT valid_audit_target,
 ADD CONSTRAINT valid_audit_subject CHECK (
 (action='business.created' AND product_id IS NULL AND invitation_id IS NULL)
 OR (action IN ('product.created','product.updated') AND product_id IS NOT NULL AND invitation_id IS NULL)
 OR (action IN ('invitation.created','invitation.accepted') AND invitation_id IS NOT NULL AND product_id IS NULL)
 );
CREATE POLICY staff_audit ON audit_events FOR INSERT WITH CHECK (
 staff_role(business_id,'{admin,employee}') AND EXISTS (SELECT FROM users WHERE id=actor_id)
 AND (action IN ('product.created','product.updated','invitation.accepted')
      OR (action='invitation.created' AND staff_role(business_id,'{admin}')))
);
