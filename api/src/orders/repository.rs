use super::service::{Line, Snapshot};
use crate::tenancy::Context;
use sqlx::PgConnection;
use uuid::Uuid;

// The unique index serializes concurrent attempts. A subsequent statement at
// READ COMMITTED can see the winning transaction after ON CONFLICT waits.
pub async fn claim(
    db: &mut PgConnection,
    ctx: &Context,
    key: Uuid,
) -> Result<(Uuid, bool), sqlx::Error> {
    let id = Uuid::new_v4();
    let inserted = sqlx::query(
        "INSERT INTO orders(id,business_id,actor_id,request_id,idempotency_key)
         SELECT $1,$2,id,$3,$4 FROM users WHERE auth_provider=identity_provider() AND provider_subject=$5
         ON CONFLICT (business_id,actor_id,idempotency_key) DO NOTHING",
    )
    .bind(id)
    .bind(ctx.business)
    .bind(ctx.request_id)
    .bind(key)
    .bind(&ctx.subject.uid)
    .execute(&mut *db)
    .await?;
    if inserted.rows_affected() == 1 {
        return Ok((id, true));
    }
    let existing = sqlx::query_scalar(
        "SELECT o.id FROM orders o JOIN users u ON u.id=o.actor_id
         WHERE o.business_id=$1 AND o.idempotency_key=$2
         AND u.auth_provider=identity_provider() AND u.provider_subject=$3",
    )
    .bind(ctx.business)
    .bind(key)
    .bind(&ctx.subject.uid)
    .fetch_one(db)
    .await?;
    Ok((existing, false))
}

pub async fn snapshot(
    db: &mut PgConnection,
    business: Uuid,
    id: Uuid,
    lines: &[Line],
) -> Result<(), sqlx::Error> {
    let (ids, quantities): (Vec<_>, Vec<_>) =
        lines.iter().map(|l| (l.product_id, l.quantity)).unzip();
    sqlx::query(
        "INSERT INTO order_items(business_id,order_id,product_id,name,slug,quantity,unit_price_minor,currency)
         SELECT $1,$2,p.id,p.name,p.slug,input.quantity,p.unit_price_minor,p.currency
         FROM unnest($3::uuid[], $4::integer[]) AS input(id,quantity)
         JOIN products p ON p.id=input.id
         WHERE p.business_id=$1 AND p.unit_price_minor IS NOT NULL"
    ).bind(business).bind(id).bind(ids).bind(quantities).execute(db).await?;
    Ok(())
}

pub async fn lines(
    db: &mut PgConnection,
    business: Uuid,
    id: Uuid,
) -> Result<Vec<Snapshot>, sqlx::Error> {
    sqlx::query_as(
        "SELECT product_id,name,slug,quantity,unit_price_minor,currency FROM order_items
         WHERE business_id=$1 AND order_id=$2 ORDER BY product_id",
    )
    .bind(business)
    .bind(id)
    .fetch_all(db)
    .await
}

pub async fn emit(db: &mut PgConnection, business: Uuid, id: Uuid) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO outbox_events(business_id,order_id,event_type) VALUES ($1,$2,'order.created')",
    )
    .bind(business)
    .bind(id)
    .execute(db)
    .await?;
    Ok(())
}
