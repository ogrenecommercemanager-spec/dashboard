use super::service::Quote;
use crate::tenancy::{self, Context};
use sqlx::{PgPool, Postgres, Transaction};
use uuid::Uuid;
type Tx<'a> = Transaction<'a, Postgres>;

pub(super) async fn owner<'a>(pool: &'a PgPool, c: &Context) -> sqlx::Result<Option<Tx<'a>>> {
    let mut tx = pool.begin().await?;
    tenancy::set_context(&mut tx, &c.subject, c.business).await?;
    if !tenancy::allowed(&mut tx, &c.subject, c.business, "payments.settings").await? {
        return Ok(None);
    }
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1,0))")
        .bind(c.business.to_string())
        .execute(&mut *tx)
        .await?;
    Ok(Some(tx))
}
#[derive(sqlx::FromRow)]
pub(super) struct Item {
    pub product_id: Uuid,
    pub price: i32,
    pub quantity: i32,
    pub available: i64,
    pub discount: i32,
    pub shipping: i32,
    pub tax: i32,
    pub rate: i32,
    pub review: Option<sqlx::types::Json<crate::cart::Review>>,
    pub variant: Option<String>,
    pub published: Option<bool>,
    pub name: String,
}
pub(super) async fn item(
    tx: &mut Tx<'_>,
    business: Uuid,
    order: Uuid,
) -> sqlx::Result<Option<Item>> {
    sqlx::query_as("SELECT o.cart_review AS review,v.sku AS variant,v.published,sku.name,i.product_id,i.unit_price_minor price,i.quantity,f.discount,f.shipping,f.tax,
 f.stock-coalesce((SELECT sum(quantity-restocked) FROM checkout_orders WHERE business_id=$1 AND product_id=i.product_id AND released_at IS NULL),0) available,
 CASE WHEN EXISTS(SELECT FROM billing_exemptions WHERE business_id=$1) OR t.ends_at>clock_timestamp() THEN 0 ELSE p.sales_bps END rate
 FROM order_items i JOIN checkout_offers f USING(business_id,product_id)
 JOIN orders o ON o.id=i.order_id AND o.business_id=i.business_id
 LEFT JOIN product_variants v ON v.business_id=i.business_id AND v.product_id=i.product_id
 JOIN products sku ON sku.business_id=$1 AND sku.id=i.product_id AND sku.currency=i.currency AND sku.unit_price_minor=i.unit_price_minor
 JOIN pricing_access a ON a.business_id=$1 AND a.commerce
 CROSS JOIN (SELECT bps sales_bps FROM effective_terms($1)) p
 CROSS JOIN (SELECT ends_at FROM trial_events WHERE business_id=$1 ORDER BY revision DESC LIMIT 1) t
 WHERE i.business_id=$1 AND i.order_id=$2 AND i.currency='USD' AND (SELECT count(*) FROM order_items WHERE order_id=$2)=1")
 .bind(business).bind(order).fetch_optional(&mut **tx).await
}
pub(super) async fn ready(tx: &mut Tx<'_>, business: Uuid) -> sqlx::Result<Option<String>> {
    sqlx::query_scalar("SELECT provider_account_id FROM stripe_accounts WHERE business_id=$1 AND state='ready' AND NOT payout_hold($1)
 AND EXISTS(SELECT FROM effective_terms($1) WHERE label NOT IN ('info','cancelled')) AND NOT EXISTS(SELECT FROM billing_access($1) WHERE stage NOT IN ('grace','extended'))
 AND checked_at>clock_timestamp()-interval '15 minutes' AND EXISTS(SELECT FROM pricing_access WHERE business_id=$1 AND commerce)")
 .bind(business).fetch_optional(&mut **tx).await
}
pub(super) async fn load(tx: &mut Tx<'_>, order: Uuid) -> sqlx::Result<Option<Quote>> {
    sqlx::query_as("SELECT order_id,quantity,restocked,shipped,
 coalesce((SELECT floor(1000*extract(epoch from recorded_at + interval '24 hours'))::bigint FROM payment_ledger WHERE order_id=$1 AND action='capture'),0) credit_until,
 account,merchandise,discount,shipping,tax,rate,fee,session_id,paid_intent IS NOT NULL paid,
 (SELECT coalesce(-sum(l.amount_minor),0)::integer FROM payment_ledger l WHERE l.order_id=$1 AND l.action='refund') refunded,
 released_at IS NOT NULL released, created_at>clock_timestamp()-interval '15 minutes' fresh FROM checkout_orders WHERE order_id=$1")
 .bind(order).fetch_optional(&mut **tx).await
}
pub(super) async fn reserve(
    tx: &mut Tx<'_>,
    business: Uuid,
    item: &Item,
    q: &Quote,
) -> sqlx::Result<()> {
    sqlx::query("INSERT INTO checkout_orders(business_id,order_id,product_id,quantity,account,merchandise,discount,shipping,tax,rate,fee)
 VALUES($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11)")
 .bind(business).bind(q.order_id).bind(item.product_id).bind(item.quantity).bind(&q.account).bind(q.merchandise).bind(q.discount).bind(q.shipping).bind(q.tax).bind(q.rate).bind(q.fee).execute(&mut **tx).await?;
    Ok(())
}
pub(super) async fn bind(tx: &mut Tx<'_>, order: Uuid, session: &str) -> sqlx::Result<()> {
    sqlx::query(
        "UPDATE checkout_orders SET session_id=$2 WHERE order_id=$1 AND session_id IS NULL",
    )
    .bind(order)
    .bind(session)
    .execute(&mut **tx)
    .await?;
    Ok(())
}
pub(super) async fn scoped<'a>(pool: &'a PgPool, account: &str) -> sqlx::Result<Tx<'a>> {
    let mut tx = pool.begin().await?;
    sqlx::query("SELECT set_config('app.checkout_account',$1,true)")
        .bind(account)
        .execute(&mut *tx)
        .await?;
    Ok(tx)
}
pub(super) async fn paid(
    tx: &mut Tx<'_>,
    order: Uuid,
    intent: &str,
    event: &str,
) -> sqlx::Result<()> {
    sqlx::query("UPDATE checkout_orders SET paid_intent=$2,event_id=$3 WHERE order_id=$1 AND paid_intent IS NULL")
 .bind(order).bind(intent).bind(event).execute(&mut **tx).await?;
    Ok(())
}

pub(crate) async fn lock_payment(tx: &mut Tx<'_>, order: Uuid) -> sqlx::Result<()> {
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1,45))")
        .bind(order.to_string())
        .execute(&mut **tx)
        .await?;
    Ok(())
}

pub(super) async fn mapped_order(
    pool: &PgPool,
    account: &str,
    intent: &str,
) -> sqlx::Result<Option<Uuid>> {
    let mut tx = scoped(pool, account).await?;
    sqlx::query_scalar("SELECT order_id FROM checkout_orders WHERE paid_intent=$1 AND account=$2")
        .bind(intent)
        .bind(account)
        .fetch_optional(&mut *tx)
        .await
}

pub(super) async fn entry(
    tx: &mut Tx<'_>,
    order: Uuid,
    intent: &str,
    action: &str,
    id: &str,
    amount: i32,
    event: &str,
) -> sqlx::Result<bool> {
    sqlx::query("INSERT INTO payment_ledger(business_id,scope,action,provider_id,order_id,amount_minor,event_id)
 SELECT business_id,account,$3,$4,order_id,$5,$6 FROM checkout_orders WHERE order_id=$1 AND paid_intent=$2
 ON CONFLICT(scope,action,provider_id) DO NOTHING")
 .bind(order).bind(intent).bind(action).bind(id).bind(amount).bind(event).execute(&mut **tx).await?;
    if action == "refund" {
        settle_stock(tx, order).await?;
    }
    sqlx::query_scalar("SELECT EXISTS(SELECT FROM payment_ledger WHERE order_id=$1 AND action=$2 AND provider_id=$3 AND amount_minor=$4)")
 .bind(order).bind(action).bind(id).bind(amount).fetch_one(&mut **tx).await
}
pub(super) async fn balance(tx: &mut Tx<'_>, order: Uuid) -> sqlx::Result<i64> {
    sqlx::query_scalar("SELECT coalesce(sum(amount_minor),0) FROM payment_ledger WHERE order_id=$1")
        .bind(order)
        .fetch_one(&mut **tx)
        .await
}
pub(super) struct Invoice<'a> {
    pub failed: bool,
    pub customer: &'a str,
    pub id: &'a str,
    pub amount: i32,
    pub event: &'a str,
    pub subscription: Option<&'a str>,
    pub period: Option<i64>,
    pub paid_at: Option<i64>,
}
pub(super) async fn invoice(pool: &PgPool, receipt: Invoice<'_>) -> sqlx::Result<bool> {
    let mut tx = pool.begin().await?;
    sqlx::query("SELECT set_config('app.invoice_customer',$1,true)")
        .bind(receipt.customer)
        .execute(&mut *tx)
        .await?;
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended(business_id::text,0)) FROM billing_setup WHERE customer_id=$1")
    .bind(receipt.customer).execute(&mut *tx).await?;
    let schedule:Option<(Option<String>,i64,i32)>=sqlx::query_as("SELECT subscription_id,first_due,monthly_cents FROM billing_schedules s JOIN billing_setup b USING(business_id) WHERE b.customer_id=$1")
 .bind(receipt.customer).fetch_optional(&mut *tx).await?;
    if let Some((subscription, first, amount)) = schedule {
        if subscription.is_none()
            || subscription.as_deref() != receipt.subscription
            || receipt.amount != amount
            || !matches!(receipt.period,Some(start) if start>=first && (receipt.failed || receipt.paid_at.is_some_and(|paid|paid>=start)))
        {
            return Ok(false);
        }
    } else if receipt.failed || receipt.subscription.is_some() {
        return Ok(false);
    }
    if receipt.failed {
        sqlx::query("INSERT INTO billing_failures(business_id,invoice_id,period_start)
          SELECT business_id,$2,$3 FROM billing_setup WHERE customer_id=$1
          AND NOT EXISTS(SELECT FROM payment_ledger WHERE scope=$1 AND action='invoice' AND period_start=$3)
          ON CONFLICT DO NOTHING").bind(receipt.customer).bind(receipt.id).bind(receipt.period).execute(&mut *tx).await?;
        tx.commit().await?;
        return Ok(true);
    }
    sqlx::query("INSERT INTO payment_ledger(business_id,scope,action,provider_id,amount_minor,event_id,subscription_id,period_start,paid_at)
 SELECT business_id,customer_id,'invoice',$2,$3,$4,$5,$6,$7 FROM billing_setup WHERE customer_id=$1
 ON CONFLICT DO NOTHING").bind(receipt.customer).bind(receipt.id).bind(receipt.amount).bind(receipt.event)
 .bind(receipt.subscription).bind(receipt.period).bind(receipt.paid_at).execute(&mut *tx).await?;
    tx.commit().await?;
    Ok(true)
}

#[derive(sqlx::FromRow)]
pub(super) struct Reservation {
    pub prior: i32,
    pub units: i32,
    pub amount: i32,
    pub fee_id: Option<String>,
    pub fee_credit: i32,
    pub done: bool,
    pub fresh: bool,
}
pub(super) async fn reservation(
    tx: &mut Tx<'_>,
    r: &super::Refund,
) -> sqlx::Result<Option<Reservation>> {
    sqlx::query_as("SELECT prior,units,amount,fee_id,fee_credit,refund_id IS NOT NULL done,requested_at>now()-interval '23 hours' fresh FROM refund_requests WHERE order_id=$1 AND (prior=$2 OR refund_id IS NULL) ORDER BY prior DESC LIMIT 1").bind(r.order_id).bind(r.prior).fetch_optional(&mut **tx).await
}
pub(super) async fn reserve_refund(
    tx: &mut Tx<'_>,
    r: &super::Refund,
    fee: Option<String>,
    credit: i32,
) -> sqlx::Result<()> {
    sqlx::query("INSERT INTO refund_requests(business_id,order_id,prior,amount,actor_id,fee_id,fee_credit,units) SELECT business_id,order_id,$2,$3,pricing_actor(),$4,$5,$6 FROM checkout_orders WHERE order_id=$1").bind(r.order_id).bind(r.prior).bind(r.amount).bind(fee).bind(credit).bind(r.units).execute(&mut **tx).await?;
    Ok(())
}
pub(super) async fn intent(tx: &mut Tx<'_>, order: Uuid) -> sqlx::Result<String> {
    sqlx::query_scalar("SELECT paid_intent FROM checkout_orders WHERE order_id=$1")
        .bind(order)
        .fetch_one(&mut **tx)
        .await
}
pub(super) async fn finish_refund(
    tx: &mut Tx<'_>,
    r: &super::Refund,
    id: &str,
    fee: Option<&str>,
    account: &str,
) -> sqlx::Result<()> {
    sqlx::query(
        "UPDATE refund_requests SET refund_id=$3,fee_refund_id=$4 WHERE order_id=$1 AND prior=$2",
    )
    .bind(r.order_id)
    .bind(r.prior)
    .bind(id)
    .bind(fee)
    .execute(&mut **tx)
    .await?;
    sqlx::query("SELECT set_config('app.checkout_account',$1,true)")
        .bind(account)
        .execute(&mut **tx)
        .await?;
    Ok(())
}

pub(super) async fn candidates(
    pool: &PgPool,
    account: &str,
    full: bool,
) -> sqlx::Result<Vec<Quote>> {
    let mut tx = scoped(pool, account).await?;
    let ids:Vec<Uuid>=sqlx::query_scalar("SELECT order_id FROM checkout_orders c WHERE account=$1 AND released_at IS NULL AND ($2 OR paid_intent IS NULL OR NOT EXISTS(SELECT FROM fulfillment_work w WHERE w.order_id=c.order_id) OR created_at>now()-interval '1 day')").bind(account).bind(full).fetch_all(&mut *tx).await?;
    let mut rows = Vec::new();
    for id in ids {
        if let Some(q) = load(&mut tx, id).await? {
            rows.push(q)
        }
    }
    Ok(rows)
}
pub(super) async fn queue(pool: &PgPool, account: &str, order: Uuid) -> sqlx::Result<bool> {
    let mut tx = scoped(pool, account).await?;
    lock_payment(&mut tx, order).await?;
    let n=sqlx::query("INSERT INTO fulfillment_work(business_id,order_id)
 SELECT business_id,order_id FROM checkout_orders c WHERE order_id=$1 AND released_at IS NULL AND paid_intent IS NOT NULL AND shipped IS FALSE AND restocked<quantity
 AND (SELECT sum(amount_minor) FROM payment_ledger WHERE order_id=c.order_id)>0 ON CONFLICT DO NOTHING")
 .bind(order).execute(&mut *tx).await?.rows_affected();
    tx.commit().await?;
    Ok(n == 1)
}
pub(super) async fn invoice_state(
    pool: &PgPool,
    customer: &str,
    id: &str,
) -> sqlx::Result<(bool, bool)> {
    let mut tx = pool.begin().await?;
    sqlx::query("SELECT set_config('app.invoice_customer',$1,true)")
        .bind(customer)
        .execute(&mut *tx)
        .await?;
    sqlx::query_as("SELECT EXISTS(SELECT FROM payment_ledger WHERE scope=$1 AND action='invoice' AND provider_id=$2),
 EXISTS(SELECT FROM billing_setup b CROSS JOIN LATERAL billing_access(b.business_id) a WHERE b.customer_id=$1 AND a.stage IN ('closed','review','suspended'))").bind(customer).bind(id).fetch_one(&mut *tx).await
}

pub(super) async fn release(pool: &PgPool, q: &Quote) -> sqlx::Result<()> {
    let mut tx = scoped(pool, &q.account).await?;
    lock_payment(&mut tx, q.order_id).await?;
    sqlx::query("UPDATE checkout_orders SET released_at=clock_timestamp() WHERE order_id=$1 AND session_id=$2 AND paid_intent IS NULL AND released_at IS NULL")
 .bind(q.order_id).bind(&q.session_id).execute(&mut *tx).await?;
    tx.commit().await
}

pub(super) async fn disputed(tx: &mut Tx<'_>, order: Uuid) -> sqlx::Result<bool> {
    sqlx::query_scalar("SELECT EXISTS(SELECT FROM payment_exceptions e WHERE order_id=$1 AND kind IN ('open','lost') AND NOT EXISTS(SELECT FROM payment_exceptions w WHERE w.account=e.account AND w.reference=e.reference AND w.kind='won'))").bind(order).fetch_one(&mut **tx).await
}
pub(super) async fn exception(
    tx: &mut Tx<'_>,
    account: &str,
    reference: &str,
    kind: &str,
    order: Option<Uuid>,
    amount: i32,
    plan: (Option<String>, i32),
) -> sqlx::Result<()> {
    sqlx::query("INSERT INTO payment_exceptions(business_id,account,reference,kind,order_id,amount,fee_id,credit)
 SELECT business_id,$1,$2,$3,$4,$5,$6,$7 FROM stripe_accounts WHERE provider_account_id=$1 ON CONFLICT DO NOTHING")
 .bind(account).bind(reference).bind(kind).bind(order).bind(amount).bind(plan.0).bind(plan.1).execute(&mut **tx).await?;
    Ok(())
}
pub(super) async fn pending_credit(
    tx: &mut Tx<'_>,
    account: &str,
    reference: &str,
) -> sqlx::Result<Option<(String, i32, bool)>> {
    sqlx::query_as("SELECT fee_id,credit,observed_at>now()-interval '23 hours' FROM payment_exceptions WHERE account=$1 AND reference=$2 AND kind='lost' AND credit>0 AND fee_refund IS NULL").bind(account).bind(reference).fetch_optional(&mut **tx).await
}
pub(super) async fn credited(
    tx: &mut Tx<'_>,
    account: &str,
    reference: &str,
    id: &str,
) -> sqlx::Result<()> {
    sqlx::query("UPDATE payment_exceptions SET fee_refund=$3 WHERE account=$1 AND reference=$2 AND kind='lost' AND fee_refund IS NULL").bind(account).bind(reference).bind(id).execute(&mut **tx).await?;
    Ok(())
}
pub(super) async fn remaining(
    tx: &mut Tx<'_>,
    order: Uuid,
    reference: &str,
) -> sqlx::Result<(i64, bool)> {
    sqlx::query_as("SELECT coalesce(sum(amount),0), EXISTS(SELECT FROM refund_requests WHERE order_id=$1 AND refund_id IS NULL) FROM payment_exceptions WHERE order_id=$1 AND kind='lost' AND reference<>$2").bind(order).bind(reference).fetch_one(&mut **tx).await
}

pub(super) async fn within_window(tx: &mut Tx<'_>, order: Uuid) -> sqlx::Result<bool> {
    sqlx::query_scalar("SELECT clock_timestamp()<recorded_at+interval '24 hours' FROM payment_ledger WHERE order_id=$1 AND action='capture'").bind(order).fetch_one(&mut **tx).await
}
pub(super) async fn pending(tx: &mut Tx<'_>, order: Uuid) -> sqlx::Result<bool> {
    sqlx::query_scalar(
        "SELECT EXISTS(SELECT FROM refund_requests WHERE order_id=$1 AND refund_id IS NULL)",
    )
    .bind(order)
    .fetch_one(&mut **tx)
    .await
}
pub(super) async fn inventory(
    tx: &mut Tx<'_>,
    order: Uuid,
    shipped: bool,
    total: i32,
) -> sqlx::Result<()> {
    sqlx::query("UPDATE checkout_orders SET shipped=$2,restocked=$3 WHERE order_id=$1")
        .bind(order)
        .bind(shipped)
        .bind(total)
        .execute(&mut **tx)
        .await?;
    settle_stock(tx, order).await
}
// Both signed refunds and owner requests hold the payment lock. Assign the
// final quantity instead of incrementing it when Stripe redelivers a refund.
async fn settle_stock(tx: &mut Tx<'_>, order: Uuid) -> sqlx::Result<()> {
    let full = balance(tx, order).await? == 0;
    if full {
        sqlx::query(
            "UPDATE checkout_orders SET restocked=quantity WHERE order_id=$1 AND shipped IS FALSE",
        )
        .bind(order)
        .execute(&mut **tx)
        .await?;
    }
    sqlx::query("UPDATE fulfillment_work SET canceled_at=clock_timestamp() WHERE order_id=$1 AND canceled_at IS NULL AND EXISTS(SELECT FROM checkout_orders WHERE order_id=$1 AND shipped IS NOT TRUE AND ($2 OR restocked=quantity))").bind(order).bind(full).execute(&mut **tx).await?;
    Ok(())
}

pub(super) async fn capture_contact(tx: &mut Tx<'_>, order: Uuid, email: &str) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO notification_contacts(business_id,order_id,email)
 SELECT business_id,order_id,$2 FROM checkout_orders WHERE order_id=$1 ON CONFLICT DO NOTHING",
    )
    .bind(order)
    .bind(email)
    .execute(&mut **tx)
    .await?;
    Ok(())
}
