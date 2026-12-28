use super::Command;
use crate::tenancy::{self, Context};
use sqlx::{PgPool, Postgres, Transaction};
use uuid::Uuid;
type Tx<'a> = Transaction<'a, Postgres>;

pub(super) async fn begin<'a>(pool: &'a PgPool, c: &Context) -> sqlx::Result<Tx<'a>> {
    let mut tx = pool.begin().await?;
    tenancy::set_context(&mut tx, &c.subject, c.business).await?;
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1,0))")
        .bind(c.business.to_string())
        .execute(&mut *tx)
        .await?;
    Ok(tx)
}
pub(super) async fn access(tx: &mut Tx<'_>, c: &Context) -> sqlx::Result<Option<(String, bool)>> {
    let owner = tenancy::allowed(tx, &c.subject, c.business, "payments.settings").await?;
    sqlx::query_as(
        "SELECT side,coalesce((SELECT commerce FROM pricing_access WHERE business_id=$1),false)
 FROM (SELECT pricing_side($1) side) s WHERE side='operator' OR (side='owner' AND $2)",
    )
    .bind(c.business)
    .bind(owner)
    .fetch_optional(&mut **tx)
    .await
}
#[derive(sqlx::FromRow)]
pub(super) struct Review {
    pub revision: i32,
    pub plan: String,
    pub side: String,
    pub active: String,
    pub same_actor: bool,
}
pub(super) async fn state(tx: &mut Tx<'_>, id: Uuid) -> sqlx::Result<Review> {
    sqlx::query_as("SELECT coalesce(e.revision,0) revision,
 CASE WHEN e.action IN ('request','counter') THEN coalesce(e.variant,e.plan) ELSE '' END plan,
 CASE WHEN e.action IN ('request','counter') THEN e.side ELSE '' END side,
 coalesce(e.actor_id=pricing_actor(),false) same_actor,
 coalesce((SELECT label FROM effective_terms($1)),'') active
 FROM (SELECT 1) seed LEFT JOIN (SELECT * FROM pricing_events WHERE business_id=$1 ORDER BY revision DESC LIMIT 1) e ON true")
 .bind(id).fetch_one(&mut **tx).await
}
pub(super) async fn append(
    tx: &mut Tx<'_>,
    c: &Context,
    side: &str,
    cmd: &Command,
) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO pricing_events(business_id,revision,actor_id,side,action,plan,request_id,variant)
 VALUES ($1,$2+1,pricing_actor(),$3,$4,CASE WHEN $5 IN ('info','cancelled') THEN 'monthly' WHEN $5='promo' THEN 'sales' ELSE $5 END,$6,CASE WHEN $5 IN ('promo','info','cancelled') THEN $5 END)",
    )
    .bind(c.business)
    .bind(cmd.revision)
    .bind(side)
    .bind(&cmd.action)
    .bind(&cmd.plan)
    .bind(c.request_id)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

#[derive(sqlx::FromRow)]
pub(super) struct Trial {
    pub revision: i32,
    pub end: String,
    pub active: bool,
}

pub(super) async fn trial(tx: &mut Tx<'_>, id: Uuid) -> sqlx::Result<Trial> {
    sqlx::query_as("SELECT coalesce(revision,0) revision,
 coalesce(to_char(ends_at AT TIME ZONE 'UTC','YYYY-MM-DD\"T\"HH24:MI:SS.US\"Z\"'),'') AS \"end\",
 coalesce(ends_at>clock_timestamp(),false) active FROM (SELECT 1) seed LEFT JOIN
 (SELECT revision,ends_at FROM trial_events WHERE business_id=$1 ORDER BY revision DESC LIMIT 1) t ON true")
 .bind(id).fetch_one(&mut **tx).await
}
pub(super) async fn extend(
    tx: &mut Tx<'_>,
    c: &Context,
    input: super::Extension,
) -> sqlx::Result<bool> {
    Ok(sqlx::query(
        "INSERT INTO trial_events(business_id,revision,actor_id,request_id,ends_at)
 SELECT business_id,revision+1,pricing_actor(),$2,ends_at+$3::integer*interval '24 hours'
 FROM trial_events WHERE business_id=$1 AND revision=$4 AND ends_at>clock_timestamp()",
    )
    .bind(c.business)
    .bind(c.request_id)
    .bind(input.days)
    .bind(input.revision)
    .execute(&mut **tx)
    .await?
    .rows_affected()
        == 1)
}

#[derive(sqlx::FromRow)]
pub(super) struct Setup {
    pub customer_id: String,
    pub session_id: String,
    pub saved: bool,
}
pub(super) async fn setup(tx: &mut Tx<'_>, id: Uuid) -> sqlx::Result<Option<Setup>> {
    sqlx::query_as("SELECT customer_id,session_id,method_id IS NOT NULL AS saved FROM billing_setup WHERE business_id=$1")
 .bind(id).fetch_optional(&mut **tx).await
}
pub(super) async fn session(
    tx: &mut Tx<'_>,
    c: &Context,
    customer: &str,
    id: &str,
) -> sqlx::Result<()> {
    sqlx::query("INSERT INTO billing_setup(business_id,customer_id,session_id,request_id) VALUES($1,$2,$3,$4)
 ON CONFLICT (business_id) DO UPDATE SET session_id=excluded.session_id, request_id=excluded.request_id WHERE billing_setup.method_id IS NULL")
 .bind(c.business).bind(customer).bind(id).bind(c.request_id).execute(&mut **tx).await?;
    Ok(())
}
pub(super) async fn confirm(tx: &mut Tx<'_>, c: &Context, method: &str) -> sqlx::Result<()> {
    sqlx::query("UPDATE billing_setup SET method_id=$2,request_id=$3 WHERE business_id=$1 AND method_id IS NULL")
 .bind(c.business).bind(method).bind(c.request_id).execute(&mut **tx).await?;
    Ok(())
}

pub(super) async fn exempt(tx: &mut Tx<'_>, id: Uuid) -> sqlx::Result<bool> {
    sqlx::query_scalar("SELECT EXISTS(SELECT FROM billing_exemptions WHERE business_id=$1)")
        .bind(id)
        .fetch_one(&mut **tx)
        .await
}
pub(super) async fn scheduled(tx: &mut Tx<'_>, id: Uuid) -> sqlx::Result<bool> {
    sqlx::query_scalar("SELECT EXISTS(SELECT FROM billing_schedules WHERE business_id=$1)")
        .bind(id)
        .fetch_one(&mut **tx)
        .await
}
#[derive(sqlx::FromRow)]
pub(super) struct Monthly {
    pub cents: i32,
    pub due: i64,
    pub future: bool,
    pub customer: Option<String>,
    pub method: Option<String>,
    pub request: Option<Uuid>,
    pub price: Option<String>,
    pub confirmed: bool,
    pub retryable: bool,
}
pub(super) async fn monthly(tx: &mut Tx<'_>, id: Uuid) -> sqlx::Result<Monthly> {
    sqlx::query_as("WITH cycle AS (SELECT coalesce((SELECT ceil(extract(epoch FROM ends_at))::bigint FROM trial_events WHERE business_id=$1 ORDER BY revision DESC LIMIT 1),0) AS anchor)
 SELECT coalesce((SELECT cents FROM effective_terms($1)),0) cents,
 coalesce(s.first_due,anchor) due,anchor>extract(epoch FROM clock_timestamp()) AS future,
 b.customer_id customer,b.method_id method,s.request_id request,s.price_id price,s.subscription_id IS NOT NULL confirmed,
 coalesce(s.requested_at>clock_timestamp()-interval '23 hours',true) retryable
 FROM cycle LEFT JOIN billing_setup b ON b.business_id=$1 LEFT JOIN billing_schedules s ON s.business_id=$1")
 .bind(id).fetch_one(&mut **tx).await
}
pub(super) async fn reserve_monthly(
    tx: &mut Tx<'_>,
    c: &Context,
    m: &Monthly,
    price: &str,
) -> sqlx::Result<()> {
    sqlx::query("INSERT INTO billing_schedules(business_id,actor_id,request_id,price_id,first_due,monthly_cents) VALUES ($1,pricing_actor(),$2,$3,$4,$5)")
 .bind(c.business).bind(c.request_id).bind(price).bind(m.due).bind(m.cents).execute(&mut **tx).await?;
    Ok(())
}
pub(super) async fn confirm_monthly(
    tx: &mut Tx<'_>,
    id: Uuid,
    subscription: &str,
) -> sqlx::Result<()> {
    sqlx::query("UPDATE billing_schedules SET subscription_id=$2 WHERE business_id=$1 AND subscription_id IS NULL")
 .bind(id).bind(subscription).execute(&mut **tx).await?;
    Ok(())
}
#[derive(serde::Serialize, sqlx::FromRow)]
pub(super) struct Receipt {
    reference: String,
    cents: i32,
    paid_on: String,
    period: String,
}
pub(super) async fn receipts(tx: &mut Tx<'_>, id: Uuid) -> sqlx::Result<Vec<Receipt>> {
    sqlx::query_as("SELECT provider_id AS reference,amount_minor cents,
 to_char(coalesce(to_timestamp(paid_at),recorded_at) AT TIME ZONE 'UTC','YYYY-MM-DD') paid_on,
 coalesce(to_char(to_timestamp(period_start) AT TIME ZONE 'UTC','YYYY-MM-DD'),'') AS period
 FROM payment_ledger WHERE business_id=$1 AND action='invoice' ORDER BY coalesce(to_timestamp(paid_at),recorded_at) DESC,provider_id")
 .bind(id).fetch_all(&mut **tx).await
}
pub(super) async fn next_due(tx: &mut Tx<'_>, id: Uuid, anchor: i64) -> sqlx::Result<String> {
    // Count calendar boundaries from the original UTC anchor. February never
    // permanently moves a subscription that began on the 31st.
    sqlx::query_scalar("WITH bounds AS (SELECT to_timestamp($2) AT TIME ZONE 'UTC' AS a,
 (SELECT to_timestamp(max(l.period_start)) AT TIME ZONE 'UTC' FROM payment_ledger l
 JOIN billing_schedules s USING(business_id,subscription_id) WHERE l.business_id=$1 AND l.action='invoice') AS last)
 SELECT to_char(a+make_interval(months=>coalesce(1+12*(extract(year FROM last)-extract(year FROM a))::int+
 (extract(month FROM last)-extract(month FROM a))::int,0)),'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"') FROM bounds")
 .bind(id).bind(anchor as f64).fetch_one(&mut **tx).await
}

pub(super) async fn billing_notice(tx: &mut Tx<'_>, id: Uuid) -> sqlx::Result<String> {
    sqlx::query_scalar(
        "WITH current_access AS (SELECT * FROM billing_access($1)),
    served AS (INSERT INTO billing_notices(business_id,period_start,stage,actor_id)
      SELECT $1,cycle,stage,pricing_actor() FROM current_access ON CONFLICT DO NOTHING)
    SELECT coalesce((SELECT stage FROM current_access),'active')",
    )
    .bind(id)
    .fetch_one(&mut **tx)
    .await
}

pub(super) async fn promo_end(tx: &mut Tx<'_>, id: Uuid) -> sqlx::Result<String> {
    sqlx::query_scalar("SELECT coalesce((SELECT to_char(expires AT TIME ZONE 'UTC','YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"') FROM effective_terms($1)),'')").bind(id).fetch_one(&mut **tx).await
}
pub(super) async fn subscription(tx: &mut Tx<'_>, id: Uuid) -> sqlx::Result<Option<String>> {
    sqlx::query_scalar("SELECT subscription_id FROM billing_schedules WHERE business_id=$1 AND subscription_id IS NOT NULL").bind(id).fetch_optional(&mut **tx).await
}

#[derive(sqlx::FromRow)]
pub(super) struct Totals {
    pub losses: i64,
    pub transfers: i64,
    pub sales: i64,
    pub refunds: i64,
    pub subscriptions: i64,
    pub fees: i64,
    pub credits: i64,
    pub merchant_cost: Option<i64>,
    pub oem_cost: Option<i64>,
    pub unresolved: bool,
}
pub(super) async fn totals(tx: &mut Tx<'_>, id: Uuid, p: &super::Period) -> sqlx::Result<Totals> {
    sqlx::query_as(include_str!("statement.sql"))
        .bind(id)
        .bind(p.year)
        .bind(p.month)
        .fetch_one(&mut **tx)
        .await
}

pub(super) async fn can_transfer(tx: &mut Tx<'_>, id: Uuid) -> sqlx::Result<bool> {
    sqlx::query_scalar("SELECT coalesce(transfer_authorized($1),false)")
        .bind(id)
        .fetch_one(&mut **tx)
        .await
}
#[derive(sqlx::FromRow)]
pub(super) struct PaymentRequest {
    pub request_id: Uuid,
    pub destination: String,
    pub cents: i32,
    pub reason: String,
    pub provider_id: Option<String>,
    pub retryable: bool,
}
pub(super) async fn payment_request(
    tx: &mut Tx<'_>,
    id: Uuid,
    key: Uuid,
) -> sqlx::Result<Option<PaymentRequest>> {
    sqlx::query_as("SELECT request_id,destination,cents,reason,provider_id,actor_id=pricing_actor() AND requested_at>clock_timestamp()-interval '23 hours' retryable FROM merchant_transfers WHERE business_id=$1 AND (request_id=$2 OR provider_id IS NULL) ORDER BY (request_id=$2) DESC LIMIT 1").bind(id).bind(key).fetch_optional(&mut **tx).await
}
pub(super) async fn destination(tx: &mut Tx<'_>, id: Uuid) -> sqlx::Result<Option<String>> {
    sqlx::query_scalar("SELECT provider_account_id FROM stripe_accounts WHERE business_id=$1 AND state='ready' AND NOT payout_hold($1) AND checked_at>clock_timestamp()-interval '15 minutes'").bind(id).fetch_optional(&mut **tx).await
}
pub(super) async fn reserve_transfer(
    tx: &mut Tx<'_>,
    id: Uuid,
    input: &super::Transfer,
    account: &str,
) -> sqlx::Result<()> {
    sqlx::query("INSERT INTO merchant_transfers(business_id,request_id,actor_id,destination,cents,reason) VALUES($1,$2,pricing_actor(),$3,$4,$5)").bind(id).bind(input.request_id).bind(account).bind(input.cents).bind(&input.reason).execute(&mut **tx).await?;
    Ok(())
}
pub(super) async fn confirm_transfer(
    tx: &mut Tx<'_>,
    key: Uuid,
    reference: &str,
) -> sqlx::Result<bool> {
    Ok(sqlx::query("UPDATE merchant_transfers SET provider_id=$2,confirmed_at=clock_timestamp() WHERE request_id=$1").bind(key).bind(reference).execute(&mut **tx).await?.rows_affected()==1)
}

pub(super) async fn issue(tx: &mut Tx<'_>, id: Uuid) -> sqlx::Result<String> {
    sqlx::query_scalar("SELECT concat_ws(' ',
 CASE WHEN EXISTS(SELECT FROM payment_exceptions WHERE business_id=$1 AND kind='disconnect' AND cleared_at IS NULL) THEN 'Checkout paused. Reconnect Stripe and have OEM verify the connection.'
 WHEN EXISTS(SELECT FROM payment_exceptions WHERE business_id=$1 AND kind='funds' AND cleared_at IS NULL) THEN 'Checkout paused. Review insufficient funds and resolve the payout with Stripe.'
 WHEN payout_hold($1) OR EXISTS(SELECT FROM stripe_accounts WHERE business_id=$1 AND state='restricted') THEN 'Checkout paused. Verify the payout account in Stripe and contact OEM.' END,
 CASE WHEN count(distinct reference)>=2 THEN 'Repeated disputes. OEM review required.'
 WHEN count(*)>0 THEN 'Review dispute status and evidence deadlines with Stripe.' END,
 CASE WHEN bool_or(credit>0 AND fee_refund IS NULL) THEN 'OEM fee credit needs reconciliation.' END)
 FROM payment_exceptions WHERE business_id=$1 AND kind IN ('open','lost','won')").bind(id).fetch_one(&mut **tx).await
}
