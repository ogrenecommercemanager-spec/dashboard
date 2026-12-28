use crate::tenancy::{self, Context};
use sqlx::{PgPool, Postgres, Transaction};
use uuid::Uuid;
type Tx<'a> = Transaction<'a, Postgres>;

pub async fn owner<'a>(pool: &'a PgPool, c: &Context) -> sqlx::Result<Option<Tx<'a>>> {
    let mut tx = pool.begin().await?;
    tenancy::set_context(&mut tx, &c.subject, c.business).await?;
    if !tenancy::allowed(&mut tx, &c.subject, c.business, "payments.settings").await? {
        return Ok(None);
    }
    Ok(Some(tx))
}
pub async fn status(tx: &mut Tx<'_>, business: Uuid) -> sqlx::Result<Option<String>> {
    sqlx::query_scalar("SELECT CASE WHEN (state='ready' AND checked_at IS NULL) OR checked_at < now()-interval '15 minutes' THEN 'expired' ELSE state END FROM stripe_accounts WHERE business_id=$1").bind(business).fetch_optional(&mut **tx).await
}
pub async fn warning(tx: &mut Tx<'_>, business: Uuid) -> sqlx::Result<Option<String>> {
    sqlx::query_scalar("SELECT to_char(payout_warning_at AT TIME ZONE 'UTC','YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"') FROM stripe_accounts WHERE business_id=$1")
        .bind(business).fetch_one(&mut **tx).await
}
pub async fn mapping(tx: &mut Tx<'_>, business: Uuid) -> sqlx::Result<Option<String>> {
    sqlx::query_scalar("SELECT provider_account_id FROM stripe_accounts WHERE business_id=$1")
        .bind(business)
        .fetch_optional(&mut **tx)
        .await
}
pub async fn bind(tx: &mut Tx<'_>, c: &Context, id: &str) -> sqlx::Result<()> {
    sqlx::query("INSERT INTO stripe_accounts(business_id,provider_account_id,request_id) VALUES ($1,$2,$3) ON CONFLICT DO NOTHING").bind(c.business).bind(id).bind(c.request_id).execute(&mut **tx).await?;
    Ok(())
}
pub async fn lock_account(tx: &mut Tx<'_>, id: &str) -> sqlx::Result<bool> {
    sqlx::query("SELECT set_config('app.stripe_account',$1,true)")
        .bind(id)
        .execute(&mut **tx)
        .await?;
    Ok(sqlx::query(
        "SELECT business_id FROM stripe_accounts WHERE provider_account_id=$1 FOR UPDATE",
    )
    .bind(id)
    .fetch_optional(&mut **tx)
    .await?
    .is_some())
}
pub async fn seen(tx: &mut Tx<'_>, event: &str) -> sqlx::Result<bool> {
    sqlx::query_scalar("SELECT EXISTS(SELECT FROM stripe_events WHERE event_id=$1)")
        .bind(event)
        .fetch_one(&mut **tx)
        .await
}
pub async fn update(
    tx: &mut Tx<'_>,
    id: &str,
    event: Option<&str>,
    request: Uuid,
    state: &str,
    warning: Option<&str>,
) -> sqlx::Result<()> {
    sqlx::query("UPDATE stripe_accounts SET state=$2,checked_at=now(),request_id=$3,payout_warning_at=$4::text::timestamptz WHERE provider_account_id=$1").bind(id).bind(state).bind(request).bind(warning).execute(&mut **tx).await?;
    if let Some(event) = event {
        sqlx::query("INSERT INTO stripe_events(event_id,provider_account_id,result,request_id) VALUES ($1,$2,$3,$4)").bind(event).bind(id).bind(state).bind(request).execute(&mut **tx).await?;
    }
    Ok(())
}
