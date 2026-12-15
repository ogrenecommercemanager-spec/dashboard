use super::repository::{self, Product};
use sqlx::PgPool;
use uuid::Uuid;

pub async fn list(
    pool: &PgPool,
    subject: &str,
    business: Uuid,
) -> Result<Option<Vec<Product>>, sqlx::Error> {
    let mut tx = pool.begin().await?;
    repository::set_context(&mut tx, subject, business).await?;
    if !repository::is_active_owner(&mut tx, subject, business).await? {
        tx.rollback().await?;
        return Ok(None);
    }
    let products = repository::products(&mut tx, business).await?;
    tx.commit().await?;
    Ok(Some(products))
}
