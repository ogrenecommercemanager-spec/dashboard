-- Disposable Compose cluster only. Keep the bootstrap identity out of the API.
DO $$
BEGIN
 IF NOT EXISTS (SELECT FROM pg_roles WHERE rolname = 'platform_runtime') THEN
   CREATE ROLE platform_runtime LOGIN PASSWORD 'local_runtime_only' NOSUPERUSER NOBYPASSRLS;
 END IF;
END $$;
GRANT SELECT, INSERT ON businesses TO platform_runtime;
GRANT SELECT ON users, memberships, products TO platform_runtime;
