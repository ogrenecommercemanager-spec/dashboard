-- Older writers also invalidate an open editor, including after a value is restored.
ALTER TABLE products ADD COLUMN version uuid NOT NULL DEFAULT gen_random_uuid();

CREATE FUNCTION rotate_product_version() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    NEW.version := gen_random_uuid();
    RETURN NEW;
END;
$$;
CREATE TRIGGER product_revision BEFORE UPDATE ON products
FOR EACH ROW EXECUTE FUNCTION rotate_product_version();
