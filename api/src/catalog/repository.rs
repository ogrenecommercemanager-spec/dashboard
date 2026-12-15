use sqlx::PgConnection;
use uuid::Uuid;

#[derive(sqlx::FromRow, serde::Serialize)]
pub struct Product {
    pub(super) id: Uuid,
    name: String,
    slug: String,
}

pub async fn set_context(
    db: &mut PgConnection,
    subject: &str,
    business: Uuid,
) -> Result<(), sqlx::Error> {
    sqlx::query("SELECT set_config('app.subject',$1,true), set_config('app.business_id',$2,true)")
        .bind(subject)
        .bind(business.to_string())
        .execute(db)
        .await?;
    Ok(())
}

pub async fn is_active_owner(
    db: &mut PgConnection,
    subject: &str,
    business: Uuid,
) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT EXISTS (
 SELECT FROM memberships m JOIN users u ON u.id=m.user_id
 WHERE u.auth_provider='local' AND u.provider_subject=$1 AND m.business_id=$2
 AND m.status='active' AND m.role='owner')",
    )
    .bind(subject)
    .bind(business)
    .fetch_one(db)
    .await
}

pub async fn products(db: &mut PgConnection, business: Uuid) -> Result<Vec<Product>, sqlx::Error> {
    sqlx::query_as("SELECT id,name,slug FROM products WHERE business_id=$1 ORDER BY slug")
        .bind(business)
        .fetch_all(db)
        .await
}

pub async fn restricted(pool: &sqlx::PgPool) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar("SELECT NOT rolsuper AND NOT rolbypassrls
 AND NOT EXISTS (SELECT FROM pg_class WHERE relname IN ('users','memberships','products','businesses','audit_events')
 AND pg_has_role(current_user,relowner,'MEMBER'))
 FROM pg_roles WHERE rolname=current_user").fetch_one(pool).await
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
 VALUES ($1,(SELECT id FROM users WHERE auth_provider='local' AND provider_subject=current_setting('app.subject')),$2,$3,$4)")
 .bind(business).bind(product).bind(action).bind(request_id).execute(db).await?;
    Ok(())
}
