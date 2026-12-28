-- One default variant until checkout can reserve stock per variant.
CREATE TABLE product_variants (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    business_id uuid NOT NULL,
    product_id uuid NOT NULL,
    sku text NOT NULL CHECK (sku ~ '^[A-Za-z0-9_-]{1,64}$'),
    published boolean NOT NULL DEFAULT false,
    UNIQUE (business_id, sku),
    UNIQUE (business_id, product_id),
    FOREIGN KEY (business_id, product_id) REFERENCES products(business_id,id)
);
ALTER TABLE product_variants ENABLE ROW LEVEL SECURITY;
ALTER TABLE product_variants FORCE ROW LEVEL SECURITY;
CREATE POLICY variant_owner ON product_variants FOR SELECT USING (catalog_owner(business_id));
