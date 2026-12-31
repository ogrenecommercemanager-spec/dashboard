-- An immutable draft event is the candidate revision. No worker consumes these receipts.
ALTER TABLE agent_events ADD UNIQUE(business_id,id,grant_id,product_id);
CREATE TABLE agent_reviews (
 business_id uuid NOT NULL,
 revision uuid NOT NULL,
 grant_id uuid NOT NULL,
 product_id uuid NOT NULL,
 product_version uuid NOT NULL,
 reviewer uuid NOT NULL REFERENCES users(id),
 request_id uuid NOT NULL UNIQUE,
 decision text NOT NULL CHECK (decision IN ('approved','rejected')),
 policy text NOT NULL DEFAULT 'description-preview-v1' CHECK (policy='description-preview-v1'),
 previous_copy text NOT NULL,
 decided_at timestamptz NOT NULL DEFAULT clock_timestamp(),
 simulated_dispatch boolean GENERATED ALWAYS AS (decision='approved') STORED,
 PRIMARY KEY(business_id,revision),
 FOREIGN KEY(business_id,revision,grant_id,product_id)
   REFERENCES agent_events(business_id,id,grant_id,product_id)
);
CREATE UNIQUE INDEX one_preview_per_grant ON agent_reviews(business_id,grant_id) WHERE simulated_dispatch;
CREATE INDEX latest_preview ON agent_reviews(business_id,product_id,decided_at DESC) WHERE simulated_dispatch;
ALTER TABLE agent_reviews ENABLE ROW LEVEL SECURITY;
ALTER TABLE agent_reviews FORCE ROW LEVEL SECURITY;
CREATE POLICY read_reviews ON agent_reviews FOR SELECT USING (staff_role(business_id,'{owner}'));
CREATE POLICY record_review ON agent_reviews FOR INSERT WITH CHECK (
 staff_role(business_id,'{owner}') AND EXISTS(SELECT FROM users WHERE id=reviewer)
 AND EXISTS(SELECT FROM agent_events e JOIN delegated_agent_grants g ON g.id=e.grant_id
   JOIN agent_controls c ON c.business_id=g.business_id
   WHERE e.id=agent_reviews.revision AND e.business_id=agent_reviews.business_id
   AND e.action='draft.saved' AND g.scope='description.draft'
   AND (agent_reviews.decision='rejected' OR (c.mode='enabled' AND g.revoked_at IS NULL
     AND g.source_role='owner' AND g.source_status='active' AND g.expires_at>clock_timestamp())))
);
