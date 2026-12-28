ALTER TABLE checkout_orders ADD UNIQUE (business_id,order_id);
-- Signed USD cents. Captures and refunds belong to a connected account,
-- invoice receipts to a platform customer. A delivery can cover several actions.
CREATE TABLE payment_ledger (
 business_id uuid NOT NULL REFERENCES businesses(id),
 scope text NOT NULL,
 action text NOT NULL CHECK(action IN ('capture','refund','invoice')),
 provider_id text NOT NULL,
 order_id uuid,
 amount_minor integer NOT NULL,
 event_id text NOT NULL,
 recorded_at timestamptz NOT NULL DEFAULT clock_timestamp(),
 PRIMARY KEY(scope,action,provider_id),
 FOREIGN KEY(business_id,order_id) REFERENCES checkout_orders(business_id,order_id),
 CHECK ((action='invoice')=(order_id IS NULL)),
 CHECK ((action='refund' AND amount_minor<0) OR (action<>'refund' AND amount_minor>0))
);
CREATE UNIQUE INDEX one_capture ON payment_ledger(order_id) WHERE action='capture';
CREATE INDEX payment_history ON payment_ledger(business_id,order_id);
ALTER TABLE payment_ledger ENABLE ROW LEVEL SECURITY;
ALTER TABLE payment_ledger FORCE ROW LEVEL SECURITY;
CREATE POLICY billing_lookup ON billing_setup FOR SELECT USING (
 customer_id=current_setting('app.invoice_customer',true)
);
CREATE POLICY ledger_read ON payment_ledger FOR SELECT USING (
 catalog_owner(business_id) OR scope=current_setting('app.invoice_customer',true)
 OR scope=current_setting('app.checkout_account',true)
);
CREATE POLICY ledger_append ON payment_ledger FOR INSERT WITH CHECK (
 (action='invoice' AND scope=current_setting('app.invoice_customer',true)
 AND EXISTS(SELECT FROM billing_setup b WHERE b.business_id=payment_ledger.business_id AND b.customer_id=scope))
 OR (action IN ('capture','refund') AND scope=current_setting('app.checkout_account',true)
 AND EXISTS(SELECT FROM checkout_orders c WHERE c.order_id=payment_ledger.order_id
 AND c.business_id=payment_ledger.business_id AND c.account=scope AND c.paid_intent IS NOT NULL))
);
