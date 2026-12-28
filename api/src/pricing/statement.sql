-- Recognition is the first local ledger observation. Keep UTC bounds half open.
WITH period AS (SELECT make_date($2,$3,1) AS d),
bounds AS (SELECT d,d::timestamp AT TIME ZONE 'UTC' AS lo,
 (d+interval '1 month') AT TIME ZONE 'UTC' AS hi FROM period),
inputs AS (
 SELECT max(cents) FILTER(WHERE kind='merchant_cost') merchant_cost,
 max(cents) FILTER(WHERE kind='oem_cost') oem_cost,
 coalesce(max(cents) FILTER(WHERE kind='external_fee_credit'),0) external_credit
 FROM statement_inputs,bounds WHERE business_id=$1 AND month_start=d
),
entries AS (
 SELECT l.*,q.fee,r.fee_credit
 FROM payment_ledger l CROSS JOIN bounds
 LEFT JOIN checkout_orders q ON q.business_id=l.business_id AND q.order_id=l.order_id
 LEFT JOIN refund_requests r ON l.action='refund' AND r.business_id=l.business_id
 AND r.order_id=l.order_id AND r.refund_id=l.provider_id
 WHERE l.business_id=$1 AND l.recorded_at>=lo AND l.recorded_at<hi
),
totals AS (
 SELECT coalesce(sum(amount_minor) FILTER(WHERE action='capture'),0) sales,
 coalesce(-sum(amount_minor) FILTER(WHERE action='refund'),0) refunds,
 coalesce(sum(amount_minor) FILTER(WHERE action='invoice'),0) subscriptions,
 coalesce(sum(fee) FILTER(WHERE action='capture'),0) fees,
 coalesce(sum(fee_credit),0) credited,
 coalesce(bool_or(action='refund' AND fee>0 AND fee_credit IS NULL),false) external_refund
 FROM entries
)
SELECT sales,refunds,subscriptions,fees,
 (SELECT coalesce(sum(amount),0) FROM payment_exceptions,bounds WHERE business_id=$1 AND kind='lost' AND observed_at>=lo AND observed_at<hi) losses,
 credited+external_credit+(SELECT coalesce(sum(credit),0) FROM payment_exceptions,bounds WHERE business_id=$1 AND fee_refund IS NOT NULL AND observed_at>=lo AND observed_at<hi) credits,merchant_cost,oem_cost,
 (SELECT coalesce(sum(cents),0) FROM merchant_transfers,bounds WHERE business_id=$1 AND confirmed_at>=lo AND confirmed_at<hi) transfers,
 EXISTS(SELECT FROM merchant_transfers,bounds WHERE business_id=$1 AND confirmed_at IS NULL AND requested_at<hi) OR EXISTS(SELECT FROM payment_exceptions WHERE business_id=$1 AND credit>0 AND fee_refund IS NULL) OR external_refund OR EXISTS(SELECT FROM refund_requests,bounds WHERE business_id=$1
 AND requested_at<hi AND refund_id IS NULL) unresolved FROM totals CROSS JOIN inputs
