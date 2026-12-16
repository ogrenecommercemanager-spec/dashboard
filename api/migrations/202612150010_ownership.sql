-- Directory lookups may include another owner. All permission checks must
-- still join the caller's own identity, including the legacy fixture path.
CREATE OR REPLACE FUNCTION catalog_owner(scope uuid) RETURNS boolean
LANGUAGE sql STABLE SECURITY INVOKER AS $$
 SELECT scope=nullif(current_setting('app.business_id',true),'')::uuid
 AND EXISTS (SELECT FROM memberships m JOIN users u ON u.id=m.user_id
 WHERE m.business_id=scope AND m.status='active' AND m.role='owner')
$$;
ALTER POLICY catalog_read ON products USING (catalog_owner(business_id));
ALTER POLICY list_owned ON businesses USING (
 identity_provider() IN ('firebase','firebase-emulator') AND
 EXISTS (SELECT FROM memberships m JOIN users u ON u.id=m.user_id
 WHERE m.business_id=businesses.id AND m.status='active' AND m.role='owner')
);
CREATE POLICY owner_directory ON memberships FOR SELECT USING (
 directory_scope(business_id) AND role='owner' AND status='active'
 AND current_setting('app.owner_directory',true)=business_id::text
);
CREATE POLICY handoff ON businesses FOR UPDATE USING (
 staff_role(id,'{owner}') AND EXISTS(SELECT FROM users WHERE users.id=primary_owner_id)
) WITH CHECK (staff_role(id,'{owner}'));
CREATE POLICY promote_admin ON memberships FOR UPDATE USING (
 directory_scope(business_id) AND role='admin' AND status='active'
 AND NOT EXISTS(SELECT FROM users WHERE id=user_id)
) WITH CHECK (directory_scope(business_id) AND role='owner' AND status='active');

ALTER TABLE users ADD COLUMN closed_request_id uuid, ADD COLUMN closed_at timestamptz,
 ADD CONSTRAINT closure_pair CHECK ((closed_request_id IS NULL)=(closed_at IS NULL));
CREATE POLICY close_identity ON users FOR UPDATE USING (
 auth_provider=identity_provider() AND auth_provider IN ('firebase','firebase-emulator')
 AND provider_subject=current_setting('app.subject',true) AND closed_at IS NULL
) WITH CHECK (closed_request_id IS NOT NULL AND closed_at IS NOT NULL);
CREATE POLICY leave_self ON memberships FOR UPDATE USING (
 current_setting('app.closing',true)='yes' AND business_id=nullif(current_setting('app.business_id',true),'')::uuid
 AND status='active' AND EXISTS(SELECT FROM users WHERE id=user_id AND auth_provider IN ('firebase','firebase-emulator'))
) WITH CHECK (status='revoked' AND EXISTS(SELECT FROM users WHERE id=user_id));
CREATE OR REPLACE FUNCTION guard_staff_change() RETURNS trigger LANGUAGE plpgsql SECURITY INVOKER
 SET search_path=pg_catalog,public AS $$
BEGIN
 IF NOT row_security_active('public.memberships') THEN RETURN NEW; END IF;
 IF EXISTS(SELECT FROM users WHERE id=OLD.user_id) THEN
   IF NEW.role=OLD.role AND NEW.status='revoked' THEN RETURN NEW; END IF;
 ELSIF NEW.role='owner' THEN
   IF OLD.role='admin' AND staff_role(OLD.business_id,'{owner}')
      AND EXISTS(SELECT FROM businesses b JOIN users u ON u.id=b.primary_owner_id
                 WHERE b.id=OLD.business_id) THEN RETURN NEW; END IF;
 ELSIF staff_role(OLD.business_id,'{owner}') OR
    (staff_role(OLD.business_id,'{admin}') AND OLD.role='employee' AND NEW.role='employee'
     AND NEW.status='revoked') THEN RETURN NEW;
 END IF;
 RAISE EXCEPTION 'staff change denied' USING ERRCODE='42501';
END $$;
-- Cancel while the departing issuer still has directory visibility.
CREATE POLICY cancel_own_pending ON invitations FOR UPDATE USING (
 pg_trigger_depth()=1 AND accepted_at IS NULL AND EXISTS(SELECT FROM users WHERE id=invited_by)
) WITH CHECK (cancelled_at IS NOT NULL AND accepted_at IS NULL);
CREATE TRIGGER cancel_on_departure BEFORE UPDATE OF status ON memberships FOR EACH ROW
 WHEN (OLD.role IN ('admin','owner') AND OLD.status='active' AND NEW.status='revoked')
 EXECUTE FUNCTION cancel_issued_invitations();

ALTER TABLE audit_events DROP CONSTRAINT valid_audit_action,
 ADD CONSTRAINT valid_audit_action CHECK (
 (action='business.created' AND num_nonnulls(product_id, invitation_id, membership_id)=0)
 OR (num_nonnulls(product_id, invitation_id, membership_id)=1 AND (
   (action IN ('product.created','product.updated') AND product_id IS NOT NULL)
   OR (action IN ('invitation.created','invitation.accepted') AND invitation_id IS NOT NULL)
   OR (action IN ('staff.promoted','staff.demoted','staff.revoked','owner.added','owner.transferred','account.closed') AND membership_id IS NOT NULL)
 ))
 );
CREATE POLICY audit_departure ON audit_events FOR INSERT WITH CHECK (
 action='account.closed' AND EXISTS(SELECT FROM users WHERE id=actor_id)
 AND EXISTS(SELECT FROM memberships m WHERE m.id=membership_id AND m.user_id=actor_id
 AND m.business_id=audit_events.business_id AND m.status='active')
);
