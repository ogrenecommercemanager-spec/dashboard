use sqlx::PgConnection;
use uuid::Uuid;

#[derive(sqlx::FromRow, serde::Serialize)]
pub struct Product {
    pub(super) id: Uuid,
    version: Uuid,
    name: String,
    slug: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    unit_price_minor: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    currency: Option<String>,
}

pub async fn products(
    db: &mut PgConnection,
    business: Uuid,
    cursor: Option<Uuid>,
    limit: i64,
) -> Result<Vec<Product>, sqlx::Error> {
    sqlx::query_as(
        "SELECT id,name,slug,unit_price_minor,currency,version FROM products WHERE business_id=$1
        AND ($2::uuid IS NULL OR id>$2) ORDER BY id LIMIT $3",
    )
    .bind(business)
    .bind(cursor)
    .bind(limit)
    .fetch_all(db)
    .await
}

pub async fn lock_version(
    db: &mut PgConnection,
    business: Uuid,
    id: Uuid,
) -> sqlx::Result<Option<Uuid>> {
    sqlx::query_scalar("SELECT version FROM products WHERE business_id=$1 AND id=$2 FOR UPDATE")
        .bind(business)
        .bind(id)
        .fetch_optional(db)
        .await
}

pub async fn save(
    db: &mut PgConnection,
    business: Uuid,
    id: Option<Uuid>,
    input: &super::service::Changes,
) -> Result<Option<Product>, sqlx::Error> {
    let query = if id.is_some() {
        "UPDATE products SET name=coalesce($3,name),slug=coalesce($4,slug),
    unit_price_minor=coalesce($5,unit_price_minor),currency=CASE WHEN $5 IS NULL THEN currency ELSE 'USD' END
  WHERE business_id=$1 AND id=$2 AND ($5 IS NULL OR currency IS NULL OR currency='USD') RETURNING id,name,slug,unit_price_minor,currency,version"
    } else {
        "INSERT INTO products(business_id,id,name,slug,unit_price_minor,currency) VALUES ($1,$2,$3,$4,$5,CASE WHEN $5 IS NOT NULL THEN 'USD' END) RETURNING id,name,slug,unit_price_minor,currency,version"
    };
    sqlx::query_as(query)
        .bind(business)
        .bind(id.unwrap_or_else(Uuid::new_v4))
        .bind(&input.name)
        .bind(&input.slug)
        .bind(input.unit_price_minor)
        .fetch_optional(db)
        .await
}

pub async fn audit(
    db: &mut PgConnection,
    business: Uuid,
    product: Uuid,
    action: &str,
    request_id: Uuid,
) -> Result<(), sqlx::Error> {
    sqlx::query("INSERT INTO audit_events(business_id,actor_id,product_id,action,request_id)
 VALUES ($1,(SELECT id FROM users WHERE auth_provider=identity_provider() AND provider_subject=current_setting('app.subject')),$2,$3,$4)")
 .bind(business).bind(product).bind(action).bind(request_id).execute(db).await.inspect_err(|_|crate::telemetry::failure("audit"))?;
    Ok(())
}

#[derive(sqlx::FromRow, serde::Serialize)]
pub struct PublicProduct {
    sku: String,
    name: String,
    unit_price_minor: i32,
    currency: String,
    in_stock: bool,
}

pub async fn public_product(
    pool: &sqlx::PgPool,
    store: &str,
    sku: &str,
) -> sqlx::Result<Option<PublicProduct>> {
    sqlx::query_as("SELECT sku,name,unit_price_minor,currency,in_stock FROM demo_public_products WHERE store=$1 AND sku=$2")
        .bind(store).bind(sku).fetch_optional(pool).await
}

#[derive(sqlx::FromRow)]
pub struct Stock {
    pub version: Uuid,
    pub stock: i32,
    pub committed: i64,
}

pub async fn lock_stock(db: &mut PgConnection, business: Uuid, request: Uuid) -> sqlx::Result<()> {
    // Match the checkout lock. Read the offer in a fresh statement after waiting.
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1,0)),set_config('app.stock_request',$2,true)")
        .bind(business.to_string()).bind(request.to_string()).execute(db).await?;
    Ok(())
}

pub async fn stock(db: &mut PgConnection, business: Uuid, id: Uuid) -> sqlx::Result<Option<Stock>> {
    sqlx::query_as(
        "SELECT stock_version AS version,stock,
        coalesce((SELECT sum(quantity-restocked) FROM checkout_orders
        WHERE business_id=$1 AND product_id=$2 AND released_at IS NULL),0) AS committed
        FROM checkout_offers WHERE business_id=$1 AND product_id=$2",
    )
    .bind(business)
    .bind(id)
    .fetch_optional(db)
    .await
}

pub async fn set_stock(
    db: &mut PgConnection,
    business: Uuid,
    id: Uuid,
    version: Uuid,
    stock: i32,
) -> sqlx::Result<Option<Uuid>> {
    sqlx::query_scalar("UPDATE checkout_offers SET stock=$4 WHERE business_id=$1 AND product_id=$2 AND stock_version=$3 RETURNING stock_version")
        .bind(business).bind(id).bind(version).bind(stock).fetch_optional(db).await
}
