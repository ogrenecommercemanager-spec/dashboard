-- Append-only handoff history. The checkout shipped flag means the goods
-- have left the merchant, including pickup, for return/restock decisions.
CREATE TABLE fulfillments (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    business_id uuid NOT NULL,
    order_id uuid NOT NULL,
    actor_id uuid NOT NULL REFERENCES users(id),
    request_id uuid NOT NULL UNIQUE,
    status text NOT NULL CHECK(status IN ('shipped','ready_for_pickup','picked_up')),
    quantity integer NOT NULL CHECK(quantity>0),
    tracking text NOT NULL CHECK(
        (status='shipped' AND tracking ~ '^[A-Za-z0-9][A-Za-z0-9 ._-]{0,99}$')
        OR (status<>'shipped' AND tracking='')),
    created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    UNIQUE(business_id,order_id,status),
    FOREIGN KEY(business_id,order_id) REFERENCES checkout_orders(business_id,order_id)
);
CREATE UNIQUE INDEX one_handoff ON fulfillments(order_id)
 WHERE status IN ('shipped','picked_up');
ALTER TABLE fulfillments ENABLE ROW LEVEL SECURITY;
ALTER TABLE fulfillments FORCE ROW LEVEL SECURITY;

CREATE FUNCTION fulfillment_member(scope uuid) RETURNS boolean
LANGUAGE sql STABLE SECURITY INVOKER AS $$
 SELECT scope=nullif(current_setting('app.business_id',true),'')::uuid
 AND EXISTS (SELECT FROM memberships m JOIN users u ON u.id=m.user_id
    WHERE m.business_id=scope AND m.status='active' AND m.role IN ('owner','admin','employee')
      AND u.closed_at IS NULL AND u.auth_provider=identity_provider()
      AND u.provider_subject=current_setting('app.subject',true))
$$;
CREATE POLICY fulfillment_history ON fulfillments FOR SELECT USING (fulfillment_member(business_id));
CREATE POLICY fulfillment_append ON fulfillments FOR INSERT WITH CHECK (
    fulfillment_member(business_id) AND actor_id=pricing_actor()
    AND order_id=nullif(current_setting('app.fulfillment_order',true),'')::uuid
);
