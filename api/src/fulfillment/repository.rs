use super::service::Change;
use sqlx::PgConnection;
use uuid::Uuid;

#[derive(sqlx::FromRow)]
pub struct Source {
    pub product: String,
    pub remaining: i32,
    pub shipped: Option<bool>,
    pub cancelled: bool,
    pub captured: bool,
    pub balance: i64,
    pub refund_pending: bool,
    pub disputed: bool,
    pub status: Option<String>,
    pub quantity: Option<i32>,
    pub tracking: Option<String>,
}

pub async fn load(
    db: &mut PgConnection,
    business: Uuid,
    order: Uuid,
) -> sqlx::Result<Option<Source>> {
    sqlx::query("SELECT set_config('app.fulfillment_order',$1,true)")
        .bind(order.to_string())
        .execute(&mut *db)
        .await?;
    sqlx::query_as(
        "SELECT s.*, f.status, f.quantity, f.tracking FROM demo_fulfillment_source s
        LEFT JOIN fulfillments f USING(business_id,order_id)
        WHERE s.business_id=$1 AND s.order_id=$2
        ORDER BY (f.status='ready_for_pickup') ASC LIMIT 1",
    )
    .bind(business)
    .bind(order)
    .fetch_optional(db)
    .await
}

pub async fn append(
    db: &mut PgConnection,
    business: Uuid,
    order: Uuid,
    request: Uuid,
    input: &Change,
) -> sqlx::Result<()> {
    sqlx::query("INSERT INTO fulfillments(business_id,order_id,actor_id,request_id,status,quantity,tracking)
        VALUES($1,$2,pricing_actor(),$3,$4,$5,$6)")
        .bind(business).bind(order).bind(request).bind(&input.status).bind(input.quantity).bind(&input.tracking)
        .execute(db).await?;
    Ok(())
}

pub async fn handoff(db: &mut PgConnection, business: Uuid, order: Uuid) -> sqlx::Result<bool> {
    Ok(
        sqlx::query("UPDATE demo_handoff SET shipped=true WHERE business_id=$1 AND order_id=$2")
            .bind(business)
            .bind(order)
            .execute(db)
            .await?
            .rows_affected()
            == 1,
    )
}
