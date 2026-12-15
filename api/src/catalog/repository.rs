use sqlx::PgConnection;
use uuid::Uuid;

#[derive(sqlx::FromRow, serde::Serialize)]
pub struct Product {
    id: Uuid,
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
 AND NOT EXISTS (SELECT FROM pg_class WHERE relname IN ('users','memberships','products','businesses')
 AND pg_has_role(current_user,relowner,'MEMBER'))
 FROM pg_roles WHERE rolname=current_user").fetch_one(pool).await
}
