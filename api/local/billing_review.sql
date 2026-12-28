-- Disposable administrator fixture, like publish_trial.sql. No runtime write grants.
CREATE OR REPLACE FUNCTION local_review(target uuid, reviewer uuid, expected_cycle bigint,
 decision text, rationale text, succession_note text DEFAULT NULL, obligations_note text DEFAULT NULL,
 domain_note text DEFAULT NULL, retention_note text DEFAULT NULL) RETURNS void LANGUAGE plpgsql AS $$
BEGIN
 PERFORM pg_advisory_xact_lock(hashtextextended(target::text,0));
 INSERT INTO billing_reviews(business_id,period_start,actor_id,action,reason,succession,obligations,domains,retention)
 SELECT target,cycle,reviewer,decision,rationale,succession_note,obligations_note,domain_note,retention_note
 FROM billing_access(target)
 WHERE cycle=expected_cycle AND stage NOT IN ('closed','extended')
 AND EXISTS(SELECT FROM pricing_access WHERE business_id=target AND operator_id=reviewer)
 AND NOT EXISTS(SELECT FROM memberships WHERE business_id=target AND user_id=reviewer AND status='active')
 AND (decision='extend' OR (decision='close' AND stage='review'
 AND succession_note LIKE 'cleared: %' AND length(trim(substr(succession_note,10)))>0
 AND obligations_note LIKE 'cleared: %' AND length(trim(substr(obligations_note,10)))>0
 AND EXISTS(SELECT FROM billing_notices WHERE business_id=target AND period_start=cycle AND stage='review')));
 IF NOT FOUND THEN RAISE EXCEPTION 'Review conditions unmet'; END IF;
END $$;
REVOKE ALL ON FUNCTION local_review(uuid,uuid,bigint,text,text,text,text,text,text) FROM PUBLIC;

CREATE OR REPLACE FUNCTION local_public_site(target uuid) RETURNS boolean LANGUAGE sql STABLE AS $$
 SELECT EXISTS(SELECT FROM trial_events WHERE business_id=target)
 AND NOT EXISTS(SELECT FROM effective_terms(target) WHERE label='cancelled')
 AND NOT EXISTS(SELECT FROM billing_access(target) WHERE stage IN ('suspended','review','closed'))
$$;
REVOKE ALL ON FUNCTION local_public_site(uuid) FROM PUBLIC;
