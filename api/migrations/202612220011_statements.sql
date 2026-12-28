-- Operator-imported monthly totals. Absence and an explicit zero are distinct.
CREATE TABLE statement_inputs (
 business_id uuid NOT NULL REFERENCES businesses(id),
 month_start date NOT NULL CHECK(extract(day FROM month_start)=1),
 kind text NOT NULL CHECK(kind IN ('merchant_cost','oem_cost','external_fee_credit')),
 cents bigint NOT NULL CHECK(cents BETWEEN 0 AND 9999999999999),
 source_ref text NOT NULL CHECK(length(trim(source_ref))>0),
 PRIMARY KEY(business_id,month_start,kind)
);
ALTER TABLE statement_inputs ENABLE ROW LEVEL SECURITY;
ALTER TABLE statement_inputs FORCE ROW LEVEL SECURITY;
CREATE POLICY statement_inputs_read ON statement_inputs FOR SELECT USING(
 pricing_side(business_id)='operator' OR (catalog_owner(business_id) AND kind!='oem_cost'));
CREATE POLICY report_sales ON checkout_orders FOR SELECT USING(pricing_side(business_id)='operator');
CREATE POLICY report_ledger ON payment_ledger FOR SELECT USING(pricing_side(business_id)='operator');
CREATE POLICY report_credits ON refund_requests FOR SELECT USING(pricing_side(business_id)='operator');
CREATE INDEX ledger_reporting_month ON payment_ledger(business_id,recorded_at);
