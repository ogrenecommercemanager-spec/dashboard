ALTER TABLE products
    ADD CONSTRAINT product_slug_syntax CHECK (slug ~ '^[a-z0-9]+(-[a-z0-9]+)*$') NOT VALID,
    ADD CONSTRAINT product_audit_key UNIQUE (business_id, id);

CREATE FUNCTION catalog_owner(scope uuid) RETURNS boolean
LANGUAGE sql STABLE SECURITY INVOKER AS $$
    SELECT scope = nullif(current_setting('app.business_id', true), '')::uuid
       AND EXISTS (SELECT FROM public.memberships m WHERE m.business_id = scope
                   AND m.status = 'active' AND m.role = 'owner')
$$;
CREATE POLICY product_create ON products FOR INSERT WITH CHECK (catalog_owner(business_id));
CREATE POLICY product_edit ON products FOR UPDATE
    USING (catalog_owner(business_id)) WITH CHECK (catalog_owner(business_id));

CREATE TABLE audit_events (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    business_id uuid NOT NULL,
    actor_id uuid NOT NULL REFERENCES users(id),
    product_id uuid NOT NULL,
    action text NOT NULL CHECK (action IN ('product.created', 'product.updated')),
    request_id uuid NOT NULL,
    created_at timestamptz NOT NULL DEFAULT now(),
    FOREIGN KEY (business_id, product_id) REFERENCES products(business_id, id)
);
CREATE INDEX audit_business_time ON audit_events (business_id, created_at);
ALTER TABLE audit_events ENABLE ROW LEVEL SECURITY;
ALTER TABLE audit_events FORCE ROW LEVEL SECURITY;
CREATE POLICY append_product_event ON audit_events FOR INSERT WITH CHECK (
    catalog_owner(business_id) AND EXISTS (SELECT FROM users WHERE id = actor_id)
);
