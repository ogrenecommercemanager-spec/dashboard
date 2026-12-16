-- Operator psql only. Keep the actual subject IDs out of the dashboard.
-- Use psql -v request_id=<uuid> and a separately authorized connection.
BEGIN READ ONLY;
SET LOCAL statement_timeout = '3s';
SET LOCAL timezone = 'UTC';
SELECT created_at, request_id, business_id, action, actor_id,
       coalesce(product_id, invitation_id, membership_id, business_id) AS target_id,
       NULL::uuid AS grant_id
  FROM audit_events WHERE request_id = :'request_id'::uuid
UNION ALL
SELECT created_at, request_id, business_id, action, actor_id,
       coalesce(product_id, business_id), grant_id
  FROM agent_events WHERE request_id = :'request_id'::uuid
UNION ALL
SELECT created_at, request_id, business_id, 'order.created', actor_id, id, NULL
  FROM orders WHERE request_id = :'request_id'::uuid
ORDER BY created_at;
ROLLBACK;
