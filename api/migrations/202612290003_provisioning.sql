-- One logical operation per first preview. The unique repo_id is the provider retry key.
CREATE TABLE provisioning_operations (
 business_id uuid PRIMARY KEY REFERENCES onboarding_sessions(business_id),
 repo_id uuid UNIQUE NOT NULL REFERENCES storefronts(repo_id),
 correlation_id uuid NOT NULL,
 attempts integer NOT NULL DEFAULT 1,
 updated_at timestamptz NOT NULL DEFAULT now()
);
ALTER TABLE provisioning_operations ENABLE ROW LEVEL SECURITY;
ALTER TABLE provisioning_operations FORCE ROW LEVEL SECURITY;
CREATE POLICY operation_owner ON provisioning_operations USING (
 staff_role(business_id,'{owner}') AND EXISTS (
 SELECT FROM storefronts s WHERE s.business_id=provisioning_operations.business_id
 AND s.repo_id=provisioning_operations.repo_id));
