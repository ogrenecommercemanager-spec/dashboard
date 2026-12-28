-- Platform customers for OEM billing. No Connect account or card details.
CREATE TABLE billing_setup (
 business_id uuid PRIMARY KEY REFERENCES businesses(id),
 customer_id text UNIQUE NOT NULL CHECK(customer_id ~ '^cus_[a-zA-Z0-9]+$'),
 session_id text UNIQUE NOT NULL CHECK(session_id ~ '^cs_test_[a-zA-Z0-9]+$'),
 method_id text UNIQUE CHECK(method_id ~ '^pm_[a-zA-Z0-9]+$'),
 request_id uuid NOT NULL
);
ALTER TABLE billing_setup ENABLE ROW LEVEL SECURITY;
ALTER TABLE billing_setup FORCE ROW LEVEL SECURITY;
CREATE POLICY owner_billing ON billing_setup USING (catalog_owner(business_id))
 WITH CHECK (catalog_owner(business_id));
