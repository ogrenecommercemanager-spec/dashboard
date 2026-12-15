-- Existing and newly created catalog entries remain unpriced until configured.
ALTER TABLE products ADD COLUMN unit_price_minor integer, ADD COLUMN currency text,
    ADD CONSTRAINT product_price_pair CHECK (
        (unit_price_minor IS NULL AND currency IS NULL) OR
        (unit_price_minor IS NOT NULL AND unit_price_minor >= 0 AND
         currency IS NOT NULL AND currency ~ '^[A-Z]{3}$')
    );

CREATE TABLE orders (
    id uuid PRIMARY KEY,
    business_id uuid NOT NULL REFERENCES businesses(id),
    actor_id uuid NOT NULL REFERENCES users(id),
    request_id uuid NOT NULL,
    idempotency_key uuid NOT NULL,
    status text NOT NULL DEFAULT 'draft' CHECK (status = 'draft'),
    created_at timestamptz NOT NULL DEFAULT now(),
    UNIQUE (business_id, id),
    UNIQUE (business_id, actor_id, idempotency_key)
);

CREATE TABLE order_items (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    business_id uuid NOT NULL,
    order_id uuid NOT NULL,
    product_id uuid NOT NULL,
    name text NOT NULL,
    slug text NOT NULL,
    quantity integer NOT NULL CHECK (quantity > 0),
    unit_price_minor integer NOT NULL CHECK (unit_price_minor >= 0),
    currency text NOT NULL CHECK (currency ~ '^[A-Z]{3}$'),
    UNIQUE (business_id, order_id, product_id),
    FOREIGN KEY (business_id, order_id) REFERENCES orders(business_id, id),
    FOREIGN KEY (business_id, product_id) REFERENCES products(business_id, id)
);

CREATE TABLE outbox_events (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    business_id uuid NOT NULL,
    order_id uuid NOT NULL,
    event_type text NOT NULL CHECK (event_type = 'order.created'),
    created_at timestamptz NOT NULL DEFAULT now(),
    UNIQUE (business_id, order_id, event_type),
    FOREIGN KEY (business_id, order_id) REFERENCES orders(business_id, id)
);

ALTER TABLE orders ENABLE ROW LEVEL SECURITY;
ALTER TABLE orders FORCE ROW LEVEL SECURITY;
CREATE POLICY draft_owner ON orders USING (
    catalog_owner(business_id) AND EXISTS (SELECT FROM users WHERE id = orders.actor_id)
);

ALTER TABLE outbox_events ENABLE ROW LEVEL SECURITY;
ALTER TABLE outbox_events FORCE ROW LEVEL SECURITY;
CREATE POLICY order_event ON outbox_events USING (
    catalog_owner(business_id) AND EXISTS (SELECT FROM orders WHERE id = outbox_events.order_id)
);

ALTER TABLE order_items ENABLE ROW LEVEL SECURITY;
ALTER TABLE order_items FORCE ROW LEVEL SECURITY;
CREATE POLICY snapshot_read ON order_items FOR SELECT USING (
    catalog_owner(business_id) AND EXISTS (SELECT FROM orders WHERE id = order_items.order_id)
);
-- Once the creation event exists the runtime cannot append lines to the snapshot.
CREATE POLICY snapshot_create ON order_items FOR INSERT WITH CHECK (
    catalog_owner(business_id) AND EXISTS (SELECT FROM orders WHERE id = order_items.order_id)
    AND NOT EXISTS (SELECT FROM outbox_events WHERE order_id = order_items.order_id)
);
