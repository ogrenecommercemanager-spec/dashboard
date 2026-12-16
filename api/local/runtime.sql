-- Disposable Compose cluster only. Keep the bootstrap identity out of the API.
DO $$
BEGIN
 IF NOT EXISTS (SELECT FROM pg_roles WHERE rolname = 'platform_runtime') THEN
   CREATE ROLE platform_runtime LOGIN PASSWORD 'local_runtime_only' NOSUPERUSER NOBYPASSRLS;
 END IF;
EXCEPTION WHEN duplicate_object OR unique_violation THEN
 -- Parallel SQLx databases share pg_authid. Only accept a committed peer creation.
 IF NOT EXISTS (SELECT FROM pg_roles WHERE rolname = 'platform_runtime'
                AND rolcanlogin AND NOT rolsuper AND NOT rolbypassrls) THEN
   RAISE;
 END IF;
END $$;
GRANT SELECT, INSERT ON businesses TO platform_runtime;
GRANT SELECT ON users, memberships, products TO platform_runtime;
GRANT INSERT (id, business_id, name, slug, unit_price_minor, currency), UPDATE (name, slug, unit_price_minor, currency) ON products TO platform_runtime;
GRANT INSERT (business_id, actor_id, product_id, action, request_id) ON audit_events TO platform_runtime;
GRANT SELECT, INSERT ON orders, order_items, outbox_events TO platform_runtime;
GRANT INSERT (id,auth_provider,provider_subject) ON users TO platform_runtime;
GRANT INSERT (id,user_id,business_id,role,status) ON memberships TO platform_runtime;
GRANT SELECT, INSERT(id,business_id,invited_by,email,role,code_hash),
 UPDATE(accepted_at,accepted_by) ON invitations TO platform_runtime;
GRANT INSERT(invitation_id) ON audit_events TO platform_runtime;
GRANT UPDATE(role,status) ON memberships TO platform_runtime;
GRANT UPDATE(cancelled_at) ON invitations TO platform_runtime;
GRANT INSERT(membership_id) ON audit_events TO platform_runtime;
GRANT SELECT, INSERT, UPDATE(mode) ON agent_controls TO platform_runtime;
GRANT SELECT, INSERT(id,business_id,product_id,membership_id,granted_by,token_hash),
 UPDATE(revoked_at) ON delegated_agent_grants TO platform_runtime;
GRANT SELECT, INSERT(id,business_id,actor_id,grant_id,product_id,request_id,action,description,slot)
 ON agent_events TO platform_runtime;
GRANT UPDATE(primary_owner_id) ON businesses TO platform_runtime;
GRANT UPDATE(closed_at,closed_request_id) ON users TO platform_runtime;
