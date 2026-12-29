-- One record per storefront and normalized hostname. Unverified external
-- requests do not reserve a global name. Disconnect preserves the ledger.
CREATE TABLE domain_records (
    business_id uuid NOT NULL REFERENCES storefronts(business_id),
    hostname text NOT NULL CHECK (hostname=lower(hostname) AND length(hostname) BETWEEN 3 AND 253),
    claimed boolean NOT NULL,
    state jsonb NOT NULL CHECK (jsonb_typeof(state)='object'),
    updated_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (business_id,hostname)
);
CREATE UNIQUE INDEX one_claim_per_host ON domain_records(hostname) WHERE claimed;
ALTER TABLE domain_records ENABLE ROW LEVEL SECURITY;
ALTER TABLE domain_records FORCE ROW LEVEL SECURITY;
CREATE POLICY domain_owner ON domain_records USING (catalog_owner(business_id))
    WITH CHECK (catalog_owner(business_id));
