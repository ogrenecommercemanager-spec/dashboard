-- Provisioned only by the disposable fixture. All amounts in USD cents per order.
CREATE TABLE checkout_offers (
 business_id uuid NOT NULL,
 product_id uuid NOT NULL,
 stock integer NOT NULL CHECK(stock>=0),
 discount integer NOT NULL CHECK(discount>=0),
 shipping integer NOT NULL CHECK(shipping>=0),
 tax integer NOT NULL CHECK(tax>=0),
 PRIMARY KEY(business_id,product_id),
 FOREIGN KEY(business_id,product_id) REFERENCES products(business_id,id)
);
CREATE TABLE checkout_orders (
 business_id uuid NOT NULL,
 order_id uuid PRIMARY KEY,
 product_id uuid NOT NULL,
 quantity integer NOT NULL CHECK(quantity>0),
 account text NOT NULL REFERENCES stripe_accounts(provider_account_id),
 merchandise integer NOT NULL CHECK(merchandise>0),
 discount integer NOT NULL CHECK(discount>=0),
 shipping integer NOT NULL CHECK(shipping>=0),
 tax integer NOT NULL CHECK(tax>=0),
 rate integer NOT NULL CHECK(rate BETWEEN 0 AND 10000),
 fee integer NOT NULL CHECK(fee BETWEEN 0 AND merchandise),
 session_id text UNIQUE CHECK(session_id ~ '^cs_test_[A-Za-z0-9]+$'),
 paid_intent text UNIQUE CHECK(paid_intent ~ '^pi_[A-Za-z0-9]+$'),
 event_id text UNIQUE,
 created_at timestamptz NOT NULL DEFAULT now(),
 CHECK ((paid_intent IS NULL)=(event_id IS NULL)),
 FOREIGN KEY(business_id,order_id) REFERENCES orders(business_id,id),
 FOREIGN KEY(business_id,product_id) REFERENCES checkout_offers(business_id,product_id)
);
ALTER TABLE checkout_offers ENABLE ROW LEVEL SECURITY;
ALTER TABLE checkout_offers FORCE ROW LEVEL SECURITY;
ALTER TABLE checkout_orders ENABLE ROW LEVEL SECURITY;
ALTER TABLE checkout_orders FORCE ROW LEVEL SECURITY;
CREATE POLICY read_offer ON checkout_offers FOR SELECT USING(catalog_owner(business_id));
CREATE POLICY read_sale ON checkout_orders FOR SELECT USING(catalog_owner(business_id)
 OR account=current_setting('app.checkout_account',true));
CREATE POLICY reserve_sale ON checkout_orders FOR INSERT WITH CHECK(catalog_owner(business_id)
 AND EXISTS (SELECT FROM stripe_accounts s WHERE s.business_id=checkout_orders.business_id
 AND s.provider_account_id=account AND s.state='ready'));
CREATE POLICY link_sale ON checkout_orders FOR UPDATE USING(catalog_owner(business_id) AND session_id IS NULL)
 WITH CHECK(catalog_owner(business_id) AND paid_intent IS NULL);
CREATE POLICY paid_sale ON checkout_orders FOR UPDATE USING(account=current_setting('app.checkout_account',true)
 AND paid_intent IS NULL AND session_id IS NOT NULL)
 WITH CHECK(account=current_setting('app.checkout_account',true) AND paid_intent IS NOT NULL);
