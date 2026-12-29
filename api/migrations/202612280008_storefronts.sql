CREATE TABLE storefronts (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    business_id uuid NOT NULL UNIQUE REFERENCES businesses(id),
    repo_id uuid NOT NULL UNIQUE DEFAULT gen_random_uuid(),
    starter_version text NOT NULL,
    primary_domain text UNIQUE,
    preview_domain text NOT NULL UNIQUE,
    status text NOT NULL DEFAULT 'pending' CHECK (status IN ('pending','failed','ready')),
    request_id uuid NOT NULL,
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now()
);
ALTER TABLE storefronts ENABLE ROW LEVEL SECURITY;
ALTER TABLE storefronts FORCE ROW LEVEL SECURITY;
CREATE POLICY provision_owner ON storefronts USING (catalog_owner(business_id))
    WITH CHECK (catalog_owner(business_id));
