use sqlx::PgPool;
use uuid::Uuid;

use super::models::Business;

pub(crate) async fn check_read_access(pool: &PgPool) -> Result<(), sqlx::Error> {
    sqlx::query("SELECT id FROM public.businesses LIMIT 0")
        .execute(pool)
        .await?;
    Ok(())
}

pub async fn create_business(pool: &PgPool, name: &str) -> Result<Business, sqlx::Error> {
    let id = Uuid::new_v4();

    sqlx::query_as::<_, Business>(
        "INSERT INTO businesses (id, name, local_demo)
         VALUES ($1, $2, true)
         RETURNING id, name",
    )
    .bind(id)
    .bind(name)
    .fetch_one(pool)
    .await
}

pub async fn find_business(pool: &PgPool, id: Uuid) -> Result<Option<Business>, sqlx::Error> {
    sqlx::query_as::<_, Business>(
        "SELECT id, name
         FROM businesses
         WHERE id = $1 AND local_demo",
    )
    .bind(id)
    .fetch_optional(pool)
    .await
}
