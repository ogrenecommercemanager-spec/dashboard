use super::service::Business;
use sqlx::PgConnection;
use uuid::Uuid;

pub async fn lock_identity(db: &mut PgConnection) -> sqlx::Result<()> {
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended(identity_provider()||current_setting('app.subject'),36))").execute(db).await?;
    Ok(())
}
pub async fn user(db: &mut PgConnection) -> sqlx::Result<Option<Uuid>> {
    sqlx::query(
        "INSERT INTO users(id,auth_provider,provider_subject)
        VALUES(gen_random_uuid(),identity_provider(),current_setting('app.subject'))
        ON CONFLICT(auth_provider,provider_subject) DO NOTHING",
    )
    .execute(&mut *db)
    .await?;
    let (id, closed): (Uuid, bool) = sqlx::query_as(
        "SELECT id,closed_at IS NOT NULL FROM users
        WHERE auth_provider=identity_provider()
        AND provider_subject=current_setting('app.subject')",
    )
    .fetch_one(db)
    .await?;
    Ok((!closed).then_some(id))
}
pub async fn list(db: &mut PgConnection, actor: Uuid) -> sqlx::Result<Vec<Business>> {
    sqlx::query_as(
        "SELECT b.id,b.name,m.role FROM businesses b
        JOIN memberships m ON b.id=m.business_id
        WHERE m.user_id=$1 AND m.role IN ('owner','employee','admin') AND m.status='active' AND NOT b.local_demo
        ORDER BY b.created_at,b.id",
    )
    .bind(actor)
    .fetch_all(db)
    .await
}
// A named conflict target also requires SELECT before the AFTER INSERT
// membership trigger runs. Only replay a key visible to the current owner.
pub async fn insert(
    db: &mut PgConnection,
    actor: Uuid,
    b: &Business,
    key: Uuid,
) -> sqlx::Result<bool> {
    Ok(sqlx::query(
        "INSERT INTO businesses(id,name,created_by,creation_key)
        VALUES($1,$2,$3,$4)
        ON CONFLICT DO NOTHING",
    )
    .bind(b.id)
    .bind(&b.name)
    .bind(actor)
    .bind(key)
    .execute(db)
    .await?
    .rows_affected()
        == 1)
}
pub async fn replay(
    db: &mut PgConnection,
    actor: Uuid,
    key: Uuid,
) -> sqlx::Result<Option<Business>> {
    sqlx::query_as(
        "SELECT b.id,b.name,m.role FROM businesses b JOIN memberships m ON m.business_id=b.id
        WHERE b.created_by=$1 AND b.creation_key=$2 AND NOT b.local_demo AND m.user_id=$1 AND m.role='owner' AND m.status='active'",
    )
    .bind(actor)
    .bind(key)
    .fetch_optional(db)
    .await
}
pub async fn audit(
    db: &mut PgConnection,
    actor: Uuid,
    id: Uuid,
    request: Uuid,
) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO audit_events(business_id,actor_id,action,request_id)
        VALUES($1,$2,'business.created',$3)",
    )
    .bind(id)
    .bind(actor)
    .bind(request)
    .execute(db)
    .await
    .inspect_err(|_| crate::telemetry::failure("audit"))?;
    Ok(())
}
