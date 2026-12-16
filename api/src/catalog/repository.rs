use sqlx::PgConnection;
use uuid::Uuid;

#[derive(sqlx::FromRow, serde::Serialize)]
pub struct Product {
    pub(super) id: Uuid,
    name: String,
    slug: String,
}

pub async fn products(
    db: &mut PgConnection,
    business: Uuid,
    cursor: Option<Uuid>,
    limit: i64,
) -> Result<Vec<Product>, sqlx::Error> {
    sqlx::query_as(
        "SELECT id,name,slug FROM products WHERE business_id=$1
        AND ($2::uuid IS NULL OR id>$2) ORDER BY id LIMIT $3",
    )
    .bind(business)
    .bind(cursor)
    .bind(limit)
    .fetch_all(db)
    .await
}

pub async fn save(
    db: &mut PgConnection,
    business: Uuid,
    id: Option<Uuid>,
    input: &super::service::Changes,
) -> Result<Option<Product>, sqlx::Error> {
    let query = if id.is_some() {
        "UPDATE products SET name=coalesce($3,name),slug=coalesce($4,slug)
  WHERE business_id=$1 AND id=$2 RETURNING id,name,slug"
    } else {
        "INSERT INTO products(business_id,id,name,slug) VALUES ($1,$2,$3,$4) RETURNING id,name,slug"
    };
    sqlx::query_as(query)
        .bind(business)
        .bind(id.unwrap_or_else(Uuid::new_v4))
        .bind(&input.name)
        .bind(&input.slug)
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
 .bind(business).bind(product).bind(action).bind(request_id).execute(db).await?;
    Ok(())
}
