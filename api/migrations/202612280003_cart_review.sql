-- NULL keeps legacy merchant drafts compatible. Application grants never allow
-- updating an order or the reviewed breakdown after insertion.
ALTER TABLE orders ADD COLUMN cart_review jsonb CHECK (
    cart_review IS NULL OR jsonb_typeof(cart_review)='object'
);

-- A guest has no membership and cannot use dashboard policies. The guest
-- identity and store bindings are provisioned only in local synthetic fixtures.
CREATE FUNCTION guest_cart_scope(scope uuid, retry_key uuid) RETURNS boolean
LANGUAGE sql STABLE SECURITY INVOKER AS $$
 SELECT scope = nullif(current_setting('app.cart_business',true),'')::uuid
    AND retry_key = nullif(current_setting('app.cart_key',true),'')::uuid
$$;
CREATE POLICY guest_create ON orders FOR INSERT WITH CHECK (
    actor_id='20000000-0000-4000-8000-000000000053' AND cart_review IS NOT NULL
    AND guest_cart_scope(business_id,idempotency_key)
);
CREATE POLICY guest_read ON orders FOR SELECT USING (
    actor_id='20000000-0000-4000-8000-000000000053' AND cart_review IS NOT NULL
    AND (guest_cart_scope(business_id,idempotency_key) OR catalog_owner(business_id))
);
CREATE FUNCTION guest_draft(scope uuid, draft uuid) RETURNS boolean
LANGUAGE sql STABLE SECURITY INVOKER AS $$
 SELECT EXISTS (SELECT FROM orders o WHERE o.business_id=scope AND o.id=draft
    AND o.cart_review IS NOT NULL AND guest_cart_scope(scope,o.idempotency_key))
$$;
CREATE POLICY guest_event_read ON outbox_events FOR SELECT USING (guest_draft(business_id,order_id));
CREATE POLICY guest_event_insert ON outbox_events FOR INSERT WITH CHECK (guest_draft(business_id,order_id));
CREATE POLICY guest_line ON order_items FOR INSERT WITH CHECK (
    guest_draft(business_id,order_id)
    AND NOT EXISTS (SELECT FROM outbox_events e WHERE e.order_id=order_items.order_id)
);
