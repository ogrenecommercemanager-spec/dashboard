use sqlx::{PgPool, Postgres, Transaction};
use uuid::Uuid;
type Tx<'a> = Transaction<'a, Postgres>;

pub async fn worker(pool: &PgPool) -> sqlx::Result<bool> {
    sqlx::query_scalar(
        "SELECT current_user='notification_worker' AND NOT rolsuper AND NOT rolbypassrls
        FROM pg_roles WHERE rolname=current_user",
    )
    .fetch_one(pool)
    .await
}

pub async fn scoped(pool: &PgPool, business: Uuid) -> sqlx::Result<Tx<'_>> {
    let mut tx = pool.begin().await?;
    sqlx::query("SELECT set_config('app.notification_business',$1,true)")
        .bind(business.to_string())
        .execute(&mut *tx)
        .await?;
    Ok(tx)
}

pub async fn expand(pool: &PgPool, business: Uuid) -> sqlx::Result<u64> {
    let mut tx = scoped(pool, business).await?;
    // Only synthetic destinations. Real recipients and eligibility are later tracers.
    let n = sqlx::query(
        "WITH picked AS (
        SELECT id FROM notification_outbox WHERE business_id=$1 AND expanded_at IS NULL
        ORDER BY created_at,id LIMIT 16 FOR UPDATE SKIP LOCKED
    ), expanded AS (
        UPDATE notification_outbox o SET expanded_at=clock_timestamp() FROM picked
        WHERE o.id=picked.id RETURNING o.id
    )
    INSERT INTO notification_deliveries(business_id,event_id,recipient,channel,destination)
    SELECT $1,e.id,r.recipient,r.channel,r.destination FROM expanded e
    CROSS JOIN (VALUES ('demo-buyer','mock_email','inbox'),('demo-staff','mock_push','device'))
    r(recipient,channel,destination) ON CONFLICT DO NOTHING",
    )
    .bind(business)
    .execute(&mut *tx)
    .await?
    .rows_affected();
    tx.commit().await?;
    Ok(n)
}

#[derive(sqlx::FromRow)]
pub struct Due {
    pub id: Uuid,
    pub channel: String,
    pub attempts: i32,
    pub expired: bool,
    pub deduplicated: bool,
}

pub async fn next(tx: &mut Tx<'_>, business: Uuid, channel: &str) -> sqlx::Result<Option<Due>> {
    sqlx::query_as(
        "SELECT id,channel,attempts,state='sending' AS expired,deduplicated
        FROM notification_deliveries WHERE business_id=$1 AND state IN ('pending','retry','sending')
        AND (channel=$2 OR ($2='mock' AND channel IN ('mock_email','mock_push'))) AND due_at<=statement_timestamp() ORDER BY due_at,id LIMIT 1 FOR UPDATE SKIP LOCKED",
    )
    .bind(business).bind(channel)
    .fetch_optional(&mut **tx)
    .await
}

pub async fn park(tx: &mut Tx<'_>, id: Uuid) -> sqlx::Result<()> {
    sqlx::query(
        "UPDATE notification_deliveries SET state='review',reason='lease_expired',
        lease=NULL,updated_at=clock_timestamp() WHERE id=$1",
    )
    .bind(id)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

pub async fn lease(tx: &mut Tx<'_>, id: Uuid, deduplicated: bool) -> sqlx::Result<Uuid> {
    sqlx::query_scalar(
        "UPDATE notification_deliveries SET state='sending',lease=gen_random_uuid(),
        reason=CASE WHEN state='sending' THEN 'lease_reclaimed' ELSE 'claimed' END,
        attempts=attempts+1,deduplicated=$2,due_at=clock_timestamp()+interval '60 seconds',
        updated_at=clock_timestamp() WHERE id=$1 RETURNING lease",
    )
    .bind(id)
    .bind(deduplicated)
    .fetch_one(&mut **tx)
    .await
}

pub async fn finish(
    pool: &PgPool,
    job: &super::Job,
    state: &str,
    reason: &str,
    seconds: i32,
) -> sqlx::Result<bool> {
    let mut tx = scoped(pool, job.business).await?;
    let n = sqlx::query(
        "UPDATE notification_deliveries SET state=$3,reason=$4,lease=NULL,
        due_at=clock_timestamp()+make_interval(secs=>$5::integer*(0.9+random()*0.2)),
        updated_at=clock_timestamp() WHERE id=$1 AND lease=$2 AND state='sending'
        AND due_at>clock_timestamp()",
    )
    .bind(job.id)
    .bind(job.lease)
    .bind(state)
    .bind(reason)
    .bind(seconds)
    .execute(&mut *tx)
    .await?
    .rows_affected();
    tx.commit().await?;
    Ok(n == 1)
}

pub async fn receipt(pool: &PgPool, job: &super::Job) -> sqlx::Result<()> {
    let mut tx = scoped(pool, job.business).await?;
    sqlx::query(
        "INSERT INTO notification_lab.receipts(business_id,delivery_id)
        VALUES($1,$2) ON CONFLICT DO NOTHING",
    )
    .bind(job.business)
    .bind(job.id)
    .execute(&mut *tx)
    .await?;
    tx.commit().await
}

pub async fn review(pool: &PgPool, business: Uuid) -> sqlx::Result<Vec<serde_json::Value>> {
    let mut tx = scoped(pool, business).await?;
    sqlx::query_scalar("SELECT jsonb_build_object('delivery',d.id,'event',e.kind,'channel',d.channel,
        'cycle',d.cycle,'attempts',d.attempts,'state',d.state,'reason',d.reason)
        FROM notification_deliveries d JOIN notification_outbox e ON e.business_id=d.business_id AND e.id=d.event_id
        WHERE d.business_id=$1 AND d.state IN ('dead_letter','review') ORDER BY d.updated_at,d.id LIMIT 100")
        .bind(business).fetch_all(&mut *tx).await
}

pub async fn repair(
    pool: &PgPool,
    business: Uuid,
    id: Uuid,
    cycle: i32,
    sent: bool,
    reason: &str,
) -> sqlx::Result<bool> {
    let mut tx = scoped(pool, business).await?;
    let n = sqlx::query(
        "UPDATE notification_deliveries SET state=CASE WHEN $4 THEN 'sent' ELSE 'pending' END,
        reason=$5,attempts=CASE WHEN $4 THEN attempts ELSE 0 END,cycle=cycle+1,
        due_at=clock_timestamp(),updated_at=clock_timestamp()
        WHERE business_id=$1 AND id=$2 AND cycle=$3 AND state IN ('review','dead_letter')",
    )
    .bind(business)
    .bind(id)
    .bind(cycle)
    .bind(sent)
    .bind(reason)
    .execute(&mut *tx)
    .await?
    .rows_affected();
    tx.commit().await?;
    Ok(n == 1)
}

pub async fn expand_email(pool: &PgPool, business: Uuid) -> sqlx::Result<u64> {
    let mut tx = scoped(pool, business).await?;
    alerts(&mut tx, business).await?;
    let n = sqlx::query(
        "WITH picked AS (
        SELECT id FROM notification_outbox WHERE business_id=$1 AND email_expanded_at IS NULL
        ORDER BY created_at,id LIMIT 16 FOR UPDATE SKIP LOCKED
        ), expanded AS (
        UPDATE notification_outbox e SET email_expanded_at=clock_timestamp() FROM picked
        WHERE e.id=picked.id RETURNING e.id)
        INSERT INTO notification_deliveries(business_id,event_id,recipient,channel,destination)
        SELECT m.business_id,m.event_id,m.recipient,'email',m.address FROM notification_lab.mail m
        JOIN expanded x ON x.id=m.event_id WHERE m.business_id=$1 ON CONFLICT DO NOTHING",
    )
    .bind(business)
    .execute(&mut *tx)
    .await?
    .rows_affected();
    tx.commit().await?;
    Ok(n)
}

pub async fn mail(pool: &PgPool, j: &super::Job) -> sqlx::Result<Option<super::email::Mail>> {
    let mut tx = scoped(pool, j.business).await?;
    sqlx::query_as(
        "SELECT m.order_id,m.kind,m.store,m.pickup,m.recipient,m.address,
        m.tracking,m.amount_minor,m.name,m.available FROM notification_lab.mail m
        JOIN notification_deliveries d USING(business_id,event_id,recipient)
        WHERE d.id=$1 AND d.lease=$2 AND d.due_at>clock_timestamp() AND d.destination=m.address",
    )
    .bind(j.id)
    .bind(j.lease)
    .fetch_optional(&mut *tx)
    .await
}

pub async fn preferences(
    db: &mut sqlx::PgConnection,
    b: Uuid,
    p: &super::push::Preferences,
) -> sqlx::Result<bool> {
    Ok(sqlx::query(
        "UPDATE notification_devices SET orders=$3,fulfillment=$4,management=$5
 WHERE business_id=$1 AND id=$2",
    )
    .bind(b)
    .bind(p.device)
    .bind(p.orders)
    .bind(p.fulfillment)
    .bind(p.management)
    .execute(db)
    .await?
    .rows_affected()
        == 1)
}

pub async fn expand_push(pool: &PgPool, b: Uuid) -> sqlx::Result<u64> {
    let mut tx = scoped(pool, b).await?;
    alerts(&mut tx, b).await?;
    let count=sqlx::query("WITH picked AS (
 SELECT id FROM notification_outbox WHERE business_id=$1 AND push_expanded_at IS NULL
 ORDER BY created_at,id LIMIT 16 FOR UPDATE SKIP LOCKED
 ), expanded AS (
 UPDATE notification_outbox e SET push_expanded_at=clock_timestamp() FROM picked
 WHERE e.id=picked.id RETURNING e.id)
 INSERT INTO notification_deliveries(business_id,event_id,recipient,channel,destination)
 SELECT t.business_id,t.event_id,t.recipient,'ios',t.destination FROM notification_lab.push_targets t
 JOIN expanded x ON x.id=t.event_id WHERE t.business_id=$1 ON CONFLICT DO NOTHING")
 .bind(b).execute(&mut *tx).await?.rows_affected();
    tx.commit().await?;
    Ok(count)
}

pub async fn target(pool: &PgPool, j: &super::Job) -> sqlx::Result<Option<(Uuid, String)>> {
    let mut tx = scoped(pool, j.business).await?;
    sqlx::query_as(
        "SELECT t.simulator,t.kind FROM notification_lab.push_targets t
 JOIN notification_deliveries d USING(business_id,event_id,recipient,destination)
 WHERE d.id=$1 AND d.channel='ios' AND d.lease=$2 AND d.due_at>clock_timestamp()",
    )
    .bind(j.id)
    .bind(j.lease)
    .fetch_optional(&mut *tx)
    .await
}

async fn alerts(tx: &mut Tx<'_>, business: Uuid) -> sqlx::Result<()> {
    // One open warning per product. Recovery re-arms the threshold.
    let alerts = [
        "UPDATE notification_outbox e SET resolved_at=now() WHERE business_id=$1 AND kind='low_stock'
        AND resolved_at IS NULL AND NOT EXISTS(SELECT FROM notification_lab.low_stock a
        WHERE a.business_id=e.business_id AND a.product_id=e.product_id)",
        "INSERT INTO notification_outbox(business_id,product_id,kind,source_key)
        SELECT business_id,product_id,'low_stock',product_id::text FROM notification_lab.low_stock a
        WHERE business_id=$1 AND NOT EXISTS(SELECT FROM notification_outbox e WHERE e.business_id=$1
        AND e.product_id=a.product_id AND e.kind='low_stock' AND e.resolved_at IS NULL)
        LIMIT 16 ON CONFLICT DO NOTHING",
        "INSERT INTO notification_outbox(business_id,order_id,kind,source_key)
        SELECT business_id,order_id,'overdue',order_id::text FROM notification_lab.overdue a
        WHERE business_id=$1 AND NOT EXISTS(SELECT FROM notification_outbox e WHERE e.business_id=$1
        AND e.order_id=a.order_id AND e.kind='overdue') LIMIT 16 ON CONFLICT DO NOTHING",
    ];
    for sql in alerts {
        sqlx::query(sql).bind(business).execute(&mut **tx).await?;
    }
    Ok(())
}
