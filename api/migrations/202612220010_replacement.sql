-- Original preset amounts remain frozen. A variant changes only newly agreed terms.
ALTER TABLE pricing_events ADD COLUMN variant text CHECK(variant IS NULL OR
 (variant IN ('info','cancelled') AND plan='monthly') OR (variant='promo' AND plan='sales'));
CREATE FUNCTION effective_terms(target uuid) RETURNS TABLE(label text,cents integer,bps integer,expires timestamptz)
LANGUAGE sql STABLE SECURITY INVOKER AS $$
 WITH accepted AS (
 SELECT *,CASE WHEN variant='promo' THEN created_at+interval '720 hours' END expiry
 FROM pricing_events WHERE business_id=target AND action='accept' ORDER BY revision DESC LIMIT 1)
 SELECT coalesce(variant,plan),CASE WHEN variant='cancelled' THEN 0 ELSE monthly_cents END,
 CASE WHEN expiry>statement_timestamp() THEN 5 ELSE sales_bps END,expiry FROM accepted
$$;
