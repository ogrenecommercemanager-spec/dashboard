-- An unknown role previously had no privileges. Never activate a pre-existing row.
DO $$
BEGIN
 IF EXISTS (SELECT FROM memberships WHERE role='catalog_only') THEN
   RAISE EXCEPTION 'Review existing catalog_only memberships before rollout';
 END IF;
END $$;

ALTER TABLE invitations ADD CONSTRAINT invitations_role_expanded
 CHECK (role IN ('employee','admin','catalog_only'));
ALTER TABLE invitations DROP CONSTRAINT invitations_role_check;

-- The existing issue policy permits only owners to issue this role.
ALTER POLICY invitation_member ON memberships WITH CHECK (
 pg_trigger_depth()=1 AND status='active' AND role IN ('admin','employee','catalog_only')
 AND EXISTS (SELECT FROM users WHERE users.id=user_id)
 AND EXISTS (SELECT FROM invitations i WHERE i.business_id=memberships.business_id
             AND i.accepted_by=memberships.user_id AND i.role=memberships.role
             AND recipient_matches(i.email,i.code_hash))
);
ALTER POLICY staff_directory ON memberships USING (
 directory_scope(business_id) AND role IN ('admin','employee','catalog_only')
);
-- guard_staff_change still restricts catalog-only changes and removals to owners.
ALTER POLICY manage_staff ON memberships USING (
 directory_scope(business_id) AND status='active' AND role IN ('admin','employee','catalog_only')
 AND NOT EXISTS (SELECT FROM users WHERE users.id=memberships.user_id)
) WITH CHECK (
 directory_scope(business_id) AND status IN ('active','revoked') AND role IN ('admin','employee','catalog_only')
);
ALTER POLICY staff_business ON businesses USING (
 identity_provider() IN ('firebase','firebase-emulator') AND
 EXISTS (SELECT FROM memberships m JOIN users u ON u.id=m.user_id
         WHERE m.business_id=businesses.id AND m.role IN ('employee','admin','catalog_only') AND m.status='active')
);

-- Preserve the owner-only price trigger and the independent fulfillment allowlist.
CREATE POLICY catalog_only_read ON products FOR SELECT USING (staff_role(business_id,'{catalog_only}'));
CREATE POLICY catalog_only_create ON products FOR INSERT WITH CHECK (
 staff_role(business_id,'{catalog_only}') AND unit_price_minor IS NULL AND currency IS NULL
);
CREATE POLICY catalog_only_edit ON products FOR UPDATE USING (staff_role(business_id,'{catalog_only}'))
 WITH CHECK (staff_role(business_id,'{catalog_only}'));
CREATE POLICY catalog_only_audit ON audit_events FOR INSERT WITH CHECK (
 staff_role(business_id,'{catalog_only}') AND EXISTS (SELECT FROM users WHERE id=actor_id)
 AND action IN ('product.created','product.updated','invitation.accepted')
);
