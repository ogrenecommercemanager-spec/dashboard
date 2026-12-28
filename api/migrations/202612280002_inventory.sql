ALTER TABLE checkout_offers ADD COLUMN stock_version uuid NOT NULL DEFAULT gen_random_uuid();
CREATE POLICY adjust_stock ON checkout_offers FOR UPDATE
 USING (catalog_owner(business_id)) WITH CHECK (catalog_owner(business_id));

CREATE TABLE inventory_movements (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    business_id uuid NOT NULL,
    product_id uuid NOT NULL,
    actor_id uuid REFERENCES users(id),
    request_id uuid UNIQUE NOT NULL,
    before_stock integer NOT NULL CHECK (before_stock >= 0),
    after_stock integer NOT NULL CHECK (after_stock >= 0 AND before_stock <> after_stock),
    version uuid NOT NULL UNIQUE,
    created_at timestamptz NOT NULL DEFAULT now(),
    FOREIGN KEY (business_id,product_id) REFERENCES checkout_offers(business_id,product_id)
);
CREATE INDEX inventory_history ON inventory_movements(business_id,product_id,created_at);
ALTER TABLE inventory_movements ENABLE ROW LEVEL SECURITY;
ALTER TABLE inventory_movements FORCE ROW LEVEL SECURITY;
CREATE POLICY read_movements ON inventory_movements FOR SELECT USING (catalog_owner(business_id));
CREATE POLICY log_stock ON inventory_movements FOR INSERT WITH CHECK (
    pg_trigger_depth() = 1 AND catalog_owner(business_id) AND actor_id = pricing_actor()
    AND request_id = nullif(current_setting('app.stock_request',true),'')::uuid
);

-- Direct fixture maintenance by the database administrator has no application actor.
-- Runtime requests require both an actor and a correlated request via the insert policy.
CREATE FUNCTION log_stock_change() RETURNS trigger LANGUAGE plpgsql SECURITY INVOKER AS $$
BEGIN
    NEW.stock_version := gen_random_uuid();
    INSERT INTO inventory_movements
        (business_id,product_id,actor_id,request_id,before_stock,after_stock,version)
    VALUES (OLD.business_id,OLD.product_id,pricing_actor(),
        coalesce(nullif(current_setting('app.stock_request',true),'')::uuid,gen_random_uuid()),
        OLD.stock,NEW.stock,NEW.stock_version);
    RETURN NEW;
END $$;
CREATE TRIGGER record_stock BEFORE UPDATE OF stock ON checkout_offers
 FOR EACH ROW WHEN (OLD.stock IS DISTINCT FROM NEW.stock) EXECUTE FUNCTION log_stock_change();
