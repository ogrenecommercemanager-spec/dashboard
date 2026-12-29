CREATE TABLE catalog_drafts (
 business_id uuid NOT NULL REFERENCES onboarding_sessions(business_id),
 id uuid NOT NULL,
 source bytea NOT NULL CHECK(octet_length(source) BETWEEN 1 AND 262144),
 brief text NOT NULL,
 generator text NOT NULL,
 suggestion text NOT NULL,
 status text NOT NULL DEFAULT 'draft' CHECK(status IN ('draft','published','rejected')),
 product_id uuid,
 approved_name text,
 description text,
 price integer CHECK(price>0),
 stock integer CHECK(stock>=0),
 created_at timestamptz NOT NULL DEFAULT now(),
 PRIMARY KEY(business_id,id),
 FOREIGN KEY(business_id,product_id) REFERENCES products(business_id,id)
);
CREATE UNIQUE INDEX one_first_listing ON catalog_drafts(business_id) WHERE status='published';
ALTER TABLE catalog_drafts ENABLE ROW LEVEL SECURITY;
ALTER TABLE catalog_drafts FORCE ROW LEVEL SECURITY;
CREATE POLICY draft_owner ON catalog_drafts USING(staff_role(business_id,'{owner}'));

CREATE TABLE generation_usage (
 business_id uuid NOT NULL,
 draft_id uuid NOT NULL,
 actor_id uuid NOT NULL REFERENCES users(id),
 cost_units integer NOT NULL DEFAULT 1 CHECK(cost_units=1),
 created_at timestamptz NOT NULL DEFAULT now(),
 PRIMARY KEY(business_id,draft_id),
 FOREIGN KEY(business_id,draft_id) REFERENCES catalog_drafts(business_id,id)
);
ALTER TABLE generation_usage ENABLE ROW LEVEL SECURITY;
ALTER TABLE generation_usage FORCE ROW LEVEL SECURITY;
CREATE POLICY cost_owner ON generation_usage USING(staff_role(business_id,'{owner}'));

-- Identity-only counters prevent a merchant from resetting the limit by switching stores.
CREATE TABLE generation_allowances (
 actor_id uuid PRIMARY KEY REFERENCES users(id),
 used integer NOT NULL DEFAULT 0 CHECK(used BETWEEN 0 AND 4)
);
ALTER TABLE generation_allowances ENABLE ROW LEVEL SECURITY;
ALTER TABLE generation_allowances FORCE ROW LEVEL SECURITY;
CREATE POLICY my_allowance ON generation_allowances USING(EXISTS(
 SELECT FROM users u WHERE u.id=actor_id AND u.auth_provider=identity_provider()
 AND u.provider_subject=current_setting('app.subject',true) AND u.closed_at IS NULL));
