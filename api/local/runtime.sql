-- Disposable Compose cluster only. Keep the bootstrap identity out of the API.
DO $$
BEGIN
 IF NOT EXISTS (SELECT FROM pg_roles WHERE rolname = 'platform_runtime') THEN
   CREATE ROLE platform_runtime LOGIN PASSWORD 'local_runtime_only' NOSUPERUSER NOBYPASSRLS;
 END IF;
EXCEPTION WHEN duplicate_object OR unique_violation THEN
 -- Parallel SQLx databases share pg_authid. Only accept a committed peer creation.
 IF NOT EXISTS (SELECT FROM pg_roles WHERE rolname = 'platform_runtime'
                AND rolcanlogin AND NOT rolsuper AND NOT rolbypassrls) THEN
   RAISE;
 END IF;
END $$;
GRANT SELECT, INSERT ON businesses TO platform_runtime;
GRANT SELECT ON users, memberships, products TO platform_runtime;
GRANT INSERT (id, business_id, name, slug, unit_price_minor, currency), UPDATE (name, slug, unit_price_minor, currency) ON products TO platform_runtime;
GRANT INSERT (business_id, actor_id, product_id, action, request_id) ON audit_events TO platform_runtime;
GRANT SELECT, INSERT ON orders, order_items, outbox_events TO platform_runtime;
GRANT INSERT (id,auth_provider,provider_subject) ON users TO platform_runtime;
GRANT INSERT (id,user_id,business_id,role,status) ON memberships TO platform_runtime;
GRANT SELECT, INSERT(id,business_id,invited_by,email,role,code_hash),
 UPDATE(accepted_at,accepted_by) ON invitations TO platform_runtime;
GRANT INSERT(invitation_id) ON audit_events TO platform_runtime;
GRANT UPDATE(role,status) ON memberships TO platform_runtime;
GRANT UPDATE(cancelled_at) ON invitations TO platform_runtime;
GRANT INSERT(membership_id) ON audit_events TO platform_runtime;
GRANT SELECT, INSERT, UPDATE(mode) ON agent_controls TO platform_runtime;
GRANT SELECT, INSERT(id,business_id,product_id,membership_id,granted_by,token_hash),
 UPDATE(revoked_at) ON delegated_agent_grants TO platform_runtime;
GRANT SELECT, INSERT(id,business_id,actor_id,grant_id,product_id,request_id,action,description,slot)
 ON agent_events TO platform_runtime;
GRANT UPDATE(primary_owner_id) ON businesses TO platform_runtime;
GRANT UPDATE(closed_at,closed_request_id) ON users TO platform_runtime;

GRANT SELECT, INSERT(business_id,provider_account_id,request_id), UPDATE(state,checked_at,request_id,payout_warning_at)
 ON stripe_accounts TO platform_runtime;
GRANT SELECT, INSERT(event_id,provider_account_id,request_id,result) ON stripe_events TO platform_runtime;
GRANT SELECT ON pricing_access TO platform_runtime;
GRANT SELECT, INSERT(business_id,revision,actor_id,side,action,plan,request_id)
 ON pricing_events TO platform_runtime;
GRANT SELECT, INSERT(business_id,revision,actor_id,request_id,ends_at) ON trial_events TO platform_runtime;
GRANT SELECT, INSERT(business_id,customer_id,session_id,request_id), UPDATE(session_id,method_id,request_id) ON billing_setup TO platform_runtime;
GRANT SELECT ON checkout_offers TO platform_runtime;
GRANT SELECT, INSERT(business_id,order_id,product_id,quantity,account,merchandise,discount,shipping,tax,rate,fee),
 UPDATE(session_id,paid_intent,event_id) ON checkout_orders TO platform_runtime;
GRANT SELECT, INSERT(business_id,scope,action,provider_id,order_id,amount_minor,event_id) ON payment_ledger TO platform_runtime;
GRANT SELECT ON billing_exemptions TO platform_runtime;
GRANT SELECT, INSERT(business_id,actor_id,request_id,price_id,first_due,monthly_cents),
 UPDATE(subscription_id) ON billing_schedules TO platform_runtime;
GRANT INSERT(subscription_id,period_start,paid_at) ON payment_ledger TO platform_runtime;
GRANT SELECT ON billing_failures,billing_reviews,billing_notices TO platform_runtime;
GRANT INSERT(business_id,invoice_id,period_start) ON billing_failures TO platform_runtime;
GRANT INSERT(business_id,period_start,stage,actor_id) ON billing_notices TO platform_runtime;
GRANT SELECT, INSERT(business_id,order_id,prior,amount,actor_id,fee_id,fee_credit),
 UPDATE(refund_id,fee_refund_id) ON refund_requests TO platform_runtime;
GRANT INSERT(variant) ON pricing_events TO platform_runtime;
GRANT SELECT ON statement_inputs TO platform_runtime;
GRANT SELECT, INSERT(business_id,request_id,actor_id,destination,cents,reason),
 UPDATE(provider_id,confirmed_at) ON merchant_transfers TO platform_runtime;
GRANT SELECT,INSERT(business_id,order_id) ON fulfillment_work TO platform_runtime;
GRANT UPDATE(released_at) ON checkout_orders TO platform_runtime;
GRANT SELECT,INSERT(business_id,account,reference,kind,order_id,amount,fee_id,credit),UPDATE(fee_refund) ON payment_exceptions TO platform_runtime;

GRANT UPDATE(shipped,restocked) ON checkout_orders TO platform_runtime;
GRANT UPDATE(canceled_at) ON fulfillment_work TO platform_runtime;
GRANT INSERT(units) ON refund_requests TO platform_runtime;

GRANT SELECT ON product_variants TO platform_runtime;
-- Local fixture only. This bootstrap-owned view deliberately exposes just
-- published fields for two fixed synthetic stores to anonymous reads.
CREATE OR REPLACE VIEW demo_listing_source WITH (security_barrier=true) AS
 SELECT s.store,v.business_id,v.product_id,v.sku,p.name,p.slug,p.unit_price_minor,p.currency,f.discount,f.shipping,f.tax,
        f.stock - coalesce((SELECT sum(c.quantity-c.restocked)
          FROM checkout_orders c WHERE c.business_id=v.business_id
          AND c.product_id=v.product_id AND c.released_at IS NULL),0) AS available
 FROM (VALUES ('cedar','10000000-0000-4000-8000-000000000001'::uuid),
              ('birch','10000000-0000-4000-8000-000000000002'::uuid)) s(store,business_id)
 JOIN product_variants v USING(business_id)
 JOIN checkout_offers f USING(business_id,product_id)
 JOIN products p ON p.business_id=v.business_id AND p.id=v.product_id
 WHERE v.published AND p.unit_price_minor>0 AND p.currency='USD';
CREATE OR REPLACE VIEW demo_cart_offers WITH (security_barrier=true) AS
 SELECT * FROM demo_listing_source
 WHERE business_id=nullif(current_setting('app.cart_business',true),'')::uuid;
GRANT SELECT ON demo_cart_offers TO platform_runtime;
CREATE OR REPLACE VIEW demo_public_products WITH (security_barrier=true) AS
 SELECT store,sku,name,unit_price_minor,currency,available>0 AS in_stock FROM demo_listing_source;
GRANT SELECT ON demo_public_products TO platform_runtime;

GRANT UPDATE(stock) ON checkout_offers TO platform_runtime;
GRANT SELECT, INSERT(business_id,product_id,actor_id,request_id,before_stock,after_stock,version)
 ON inventory_movements TO platform_runtime;

GRANT SELECT, INSERT(business_id,order_id,actor_id,request_id,status,quantity,tracking)
 ON fulfillments TO platform_runtime;

-- Local-only projections. Explicit member and order predicates apply even
-- when the fixture bootstrap owner reads tables with forced row policies.
CREATE OR REPLACE VIEW demo_fulfillment_source WITH (security_barrier=true) AS
 SELECT c.business_id,c.order_id,i.name AS product,c.quantity-c.restocked AS remaining,
    c.shipped,c.released_at IS NOT NULL OR w.canceled_at IS NOT NULL AS cancelled,
    EXISTS(SELECT FROM payment_ledger l WHERE l.order_id=c.order_id
        AND l.scope=c.account AND l.action='capture' AND l.provider_id=c.paid_intent
        AND l.amount_minor=c.merchandise::bigint+c.shipping+c.tax) AS captured,
    coalesce((SELECT sum(amount_minor) FROM payment_ledger l WHERE l.order_id=c.order_id),0) AS balance,
    EXISTS(SELECT FROM refund_requests r WHERE r.order_id=c.order_id AND r.refund_id IS NULL) AS refund_pending,
    EXISTS(SELECT FROM payment_exceptions e WHERE e.order_id=c.order_id AND
      (e.kind='lost' OR (e.kind='open' AND NOT EXISTS(SELECT FROM payment_exceptions x
       WHERE x.account=e.account AND x.reference=e.reference AND x.kind='won')))) AS disputed
 FROM checkout_orders c
 JOIN order_items i USING(business_id,order_id,product_id)
 LEFT JOIN fulfillment_work w USING(business_id,order_id)
 WHERE fulfillment_member(c.business_id)
   AND c.order_id=nullif(current_setting('app.fulfillment_order',true),'')::uuid;
GRANT SELECT ON demo_fulfillment_source TO platform_runtime;

-- Keep payment identifiers and refund privileges out of the staff path.
CREATE OR REPLACE VIEW demo_handoff WITH (security_barrier=true) AS
 SELECT business_id,order_id,shipped FROM checkout_orders c
 WHERE c.shipped IS FALSE AND fulfillment_member(c.business_id)
 AND c.order_id=nullif(current_setting('app.fulfillment_order',true),'')::uuid
 AND EXISTS(SELECT FROM fulfillments f WHERE f.order_id=c.order_id
    AND f.actor_id=pricing_actor() AND f.status IN ('shipped','picked_up'));
GRANT SELECT,UPDATE(shipped) ON demo_handoff TO platform_runtime;

-- Local trigger privilege only. The request role cannot dispatch or inspect jobs.
GRANT INSERT(business_id,order_id,kind,source_key) ON notification_outbox TO platform_runtime;
GRANT INSERT ON notification_contacts TO platform_runtime;
GRANT SELECT(id,business_id),UPDATE(orders,fulfillment,management) ON notification_devices TO platform_runtime;

GRANT SELECT, INSERT (business_id, starter_version, preview_domain, request_id),
    UPDATE (status, request_id, updated_at) ON storefronts TO platform_runtime;

GRANT SELECT, INSERT (business_id,hostname,claimed,state),
    UPDATE (claimed,state,updated_at) ON domain_records TO platform_runtime;
GRANT UPDATE (primary_domain) ON storefronts TO platform_runtime;

GRANT SELECT, INSERT(user_id), UPDATE(used_at) ON verification_challenges TO platform_runtime;
GRANT SELECT, INSERT(business_id,challenge_id), UPDATE(current_step,version,timezone,reference,last_error,updated_at)
    ON onboarding_sessions TO platform_runtime;
GRANT SELECT, INSERT(business_id,request_id,step,version) ON onboarding_step_events TO platform_runtime;

GRANT SELECT,INSERT(business_id,id,source,brief,generator,suggestion),
 UPDATE(status,product_id,approved_name,description,price,stock) ON catalog_drafts TO platform_runtime;
GRANT SELECT,INSERT(business_id,draft_id,actor_id) ON generation_usage TO platform_runtime;
GRANT SELECT,INSERT(actor_id),UPDATE(used) ON generation_allowances TO platform_runtime;
-- Local listing projection only. No cart or checkout grant for a wizard product.
CREATE OR REPLACE VIEW demo_public_products WITH (security_barrier=true) AS
 SELECT store,sku,name,unit_price_minor,currency,available>0 AS in_stock FROM demo_listing_source
 UNION ALL
 SELECT 'shop-'||d.id::text,'FIRST',p.name,p.unit_price_minor,p.currency,d.stock>0
 FROM catalog_drafts d JOIN products p ON p.business_id=d.business_id AND p.id=d.product_id
 WHERE d.status='published' AND p.currency='USD' AND p.unit_price_minor>0;
GRANT SELECT,INSERT(business_id,repo_id,correlation_id),UPDATE(correlation_id,attempts,updated_at)
 ON provisioning_operations TO platform_runtime;
GRANT UPDATE(legal_confirmed,contact,tax_confirmed,shipping_minor,launched_at)
 ON onboarding_sessions TO platform_runtime;
GRANT SELECT,INSERT(business_id,order_id,payment_id,amount_minor) ON onboarding_rehearsals TO platform_runtime;
GRANT SELECT, INSERT(business_id,revision,grant_id,product_id,product_version,reviewer,request_id,decision,previous_copy)
 ON agent_reviews TO platform_runtime;
