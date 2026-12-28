use super::service::Review;
use sqlx::PgConnection;
use uuid::Uuid;

#[derive(sqlx::FromRow)]
pub struct Offer {
    pub product_id: Uuid,
    pub name: String,
    pub slug: String,
    pub unit_price_minor: i32,
    pub available: i64,
    pub discount: i32,
    pub shipping: i32,
    pub tax: i32,
}

pub async fn offer(
    db: &mut PgConnection,
    business: Uuid,
    sku: &str,
) -> sqlx::Result<Option<Offer>> {
    sqlx::query("SELECT set_config('app.cart_business',$1,true)")
        .bind(business.to_string())
        .execute(&mut *db)
        .await?;
    sqlx::query_as(
        "SELECT product_id,name,slug,unit_price_minor,available,discount,shipping,tax
        FROM demo_cart_offers WHERE business_id=$1 AND sku=$2",
    )
    .bind(business)
    .bind(sku)
    .fetch_optional(db)
    .await
}

pub async fn prior(
    db: &mut PgConnection,
    business: Uuid,
    key: Uuid,
) -> sqlx::Result<Option<(Uuid, sqlx::types::Json<Review>)>> {
    // Match the checkout lock. A second statement sees a concurrent winner.
    sqlx::query(
        "SELECT pg_advisory_xact_lock(hashtextextended($1,0)),
        set_config('app.cart_business',$1,true),set_config('app.cart_key',$2,true)",
    )
    .bind(business.to_string())
    .bind(key.to_string())
    .execute(&mut *db)
    .await?;
    sqlx::query_as("SELECT id,cart_review FROM orders WHERE business_id=$1 AND idempotency_key=$2 AND cart_review IS NOT NULL")
        .bind(business).bind(key).fetch_optional(db).await
}

pub async fn save(
    db: &mut PgConnection,
    business: Uuid,
    key: Uuid,
    request: Uuid,
    offer: &Offer,
    review: &Review,
) -> sqlx::Result<Uuid> {
    let id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO orders(id,business_id,actor_id,request_id,idempotency_key,cart_review)
        VALUES($1,$2,'20000000-0000-4000-8000-000000000053',$3,$4,$5)",
    )
    .bind(id)
    .bind(business)
    .bind(request)
    .bind(key)
    .bind(sqlx::types::Json(review))
    .execute(&mut *db)
    .await?;
    sqlx::query("INSERT INTO order_items(business_id,order_id,product_id,name,slug,quantity,unit_price_minor,currency)
        VALUES($1,$2,$3,$4,$5,$6,$7,'USD')")
        .bind(business).bind(id).bind(offer.product_id).bind(&offer.name).bind(&offer.slug)
        .bind(review.quantity).bind(offer.unit_price_minor).execute(&mut *db).await?;
    crate::orders::repository::emit(db, business, id).await?;
    Ok(id)
}
