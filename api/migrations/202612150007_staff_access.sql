-- Staff directory scope is transaction-local and set only after checking the caller.
-- Every capability predicate must still use the actor's own row, even during
-- directory reads when other staff memberships are visible.
CREATE OR REPLACE FUNCTION staff_role(scope uuid, roles text[]) RETURNS boolean
LANGUAGE sql STABLE SECURITY INVOKER AS $$
 SELECT identity_provider() IN ('firebase','firebase-emulator')
    AND scope = nullif(current_setting('app.business_id',true),'')::uuid
    AND EXISTS (SELECT FROM memberships m JOIN users u ON u.id=m.user_id
                WHERE m.business_id=scope AND m.status='active' AND m.role=ANY(roles))
$$;
ALTER POLICY staff_business ON businesses USING (
 identity_provider() IN ('firebase','firebase-emulator') AND
 EXISTS (SELECT FROM memberships m JOIN users u ON u.id=m.user_id
         WHERE m.business_id=businesses.id AND m.role IN ('employee','admin') AND m.status='active')
);
CREATE FUNCTION directory_scope(scope uuid) RETURNS boolean
LANGUAGE sql STABLE AS $$
 SELECT identity_provider() IN ('firebase','firebase-emulator')
   AND scope=nullif(current_setting('app.business_id',true),'')::uuid
   AND scope=nullif(current_setting('app.staff_directory',true),'')::uuid
$$;
CREATE POLICY staff_directory ON memberships FOR SELECT USING (
 directory_scope(business_id) AND role IN ('admin','employee')
);
CREATE POLICY manage_staff ON memberships FOR UPDATE USING (
 directory_scope(business_id) AND status='active' AND role IN ('admin','employee')
 AND NOT EXISTS (SELECT FROM users WHERE users.id=memberships.user_id)
) WITH CHECK (
 directory_scope(business_id) AND status IN ('active','revoked') AND role IN ('admin','employee')
);
-- Recheck the manager against their own active row without recursive RLS.
CREATE FUNCTION guard_staff_change() RETURNS trigger LANGUAGE plpgsql SECURITY INVOKER
 SET search_path=pg_catalog,public AS $$
BEGIN
 IF NOT row_security_active('public.memberships') THEN RETURN NEW; END IF;
 IF staff_role(OLD.business_id,'{owner}') OR
    (staff_role(OLD.business_id,'{admin}') AND OLD.role='employee' AND NEW.role='employee'
     AND NEW.status='revoked') THEN RETURN NEW; END IF;
 RAISE EXCEPTION 'staff change denied' USING ERRCODE='42501';
END $$;
CREATE TRIGGER staff_change BEFORE UPDATE OF role,status ON memberships
 FOR EACH ROW EXECUTE FUNCTION guard_staff_change();

-- Demoted or removed administrators cannot leave a usable invitation behind.
ALTER TABLE invitations ADD COLUMN cancelled_at timestamptz;
ALTER POLICY accept_once ON invitations USING (
 recipient_matches(email,code_hash) AND accepted_at IS NULL
 AND cancelled_at IS NULL AND expires_at>statement_timestamp()
);
CREATE POLICY cancel_staff_invitations ON invitations FOR UPDATE USING (
 pg_trigger_depth()=1 AND staff_role(business_id,'{owner}') AND accepted_at IS NULL
) WITH CHECK (cancelled_at IS NOT NULL AND accepted_at IS NULL);
CREATE FUNCTION guard_cancellation() RETURNS trigger LANGUAGE plpgsql SECURITY INVOKER AS $$
BEGIN
 IF pg_trigger_depth()<>2 OR NEW.cancelled_at IS NULL THEN
   RAISE EXCEPTION 'invalid cancellation' USING ERRCODE='42501';
 END IF;
 RETURN NEW;
END $$;
CREATE TRIGGER cancel_only BEFORE UPDATE OF cancelled_at ON invitations
 FOR EACH ROW EXECUTE FUNCTION guard_cancellation();
CREATE FUNCTION cancel_issued_invitations() RETURNS trigger LANGUAGE plpgsql SECURITY INVOKER
 SET search_path=pg_catalog,public AS $$
BEGIN
 UPDATE public.invitations SET cancelled_at=now() WHERE invited_by=OLD.user_id
 AND business_id=OLD.business_id AND accepted_at IS NULL AND cancelled_at IS NULL;
 RETURN NEW;
END $$;
CREATE TRIGGER cancel_on_loss AFTER UPDATE ON memberships FOR EACH ROW
 WHEN (OLD.role='admin' AND (NEW.role<>'admin' OR NEW.status<>'active'))
 EXECUTE FUNCTION cancel_issued_invitations();

ALTER TABLE memberships ADD UNIQUE(business_id,id);
ALTER TABLE audit_events ADD COLUMN membership_id uuid,
 ADD FOREIGN KEY(business_id,membership_id) REFERENCES memberships(business_id,id),
 DROP CONSTRAINT valid_audit_subject,
 ADD CONSTRAINT valid_audit_action CHECK (
 (action='business.created' AND num_nonnulls(product_id, invitation_id, membership_id)=0)
 OR (num_nonnulls(product_id, invitation_id, membership_id)=1 AND (
   (action IN ('product.created','product.updated') AND product_id IS NOT NULL)
   OR (action IN ('invitation.created','invitation.accepted') AND invitation_id IS NOT NULL)
   OR (action IN ('staff.promoted','staff.demoted','staff.revoked') AND membership_id IS NOT NULL)
 ))
 );
CREATE POLICY admin_revocation_event ON audit_events FOR INSERT WITH CHECK (
 staff_role(business_id,'{admin}') AND action='staff.revoked'
 AND EXISTS(SELECT FROM users WHERE id=actor_id)
);
