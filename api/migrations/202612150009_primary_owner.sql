-- Ownership provenance stays in created_by. A handoff must point at a live
-- owner in this business by commit, including when two owners leave at once.
ALTER TABLE memberships ADD CONSTRAINT owner_target
 UNIQUE (business_id,user_id,role,status);

ALTER TABLE businesses
 ADD COLUMN primary_owner_id uuid,
 ADD COLUMN required_owner_role text GENERATED ALWAYS AS ('owner'::text) STORED,
 ADD COLUMN required_owner_status text GENERATED ALWAYS AS ('active'::text) STORED;

-- Prefer the founder. Fail validation on an existing orphan rather than
-- silently restoring a revoked account.
UPDATE businesses b SET primary_owner_id=(
 SELECT m.user_id FROM memberships m
 WHERE m.business_id=b.id AND m.role='owner' AND m.status='active'
 ORDER BY (m.user_id=b.created_by) DESC, m.id LIMIT 1
) WHERE b.created_by IS NOT NULL;

CREATE FUNCTION initialize_primary_owner() RETURNS trigger
 LANGUAGE plpgsql SECURITY INVOKER AS $$
BEGIN
 NEW.primary_owner_id := NEW.created_by;
 RETURN NEW;
END $$;
CREATE TRIGGER primary_owner_on_create BEFORE INSERT ON businesses
 FOR EACH ROW EXECUTE FUNCTION initialize_primary_owner();

-- Legacy local fixtures have no creator. On real creation the existing AFTER
-- INSERT trigger supplies the membership before this deferred check runs.
ALTER TABLE businesses
 ADD CONSTRAINT primary_owner_required CHECK (created_by IS NULL OR primary_owner_id IS NOT NULL),
 ADD CONSTRAINT active_primary_owner
 FOREIGN KEY (id,primary_owner_id,required_owner_role,required_owner_status)
 REFERENCES memberships(business_id,user_id,role,status)
 DEFERRABLE INITIALLY DEFERRED;
