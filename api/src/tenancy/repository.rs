use sqlx::PgConnection;
use uuid::Uuid;

pub async fn set_context(
    db: &mut PgConnection,
    subject: &super::Identity,
    business: Uuid,
) -> Result<(), sqlx::Error> {
    sqlx::query("SELECT set_config('app.subject',$1,true), set_config('app.business_id',$2,true), set_config('app.provider',$3,true)")
        .bind(&subject.uid)
        .bind(business.to_string()).bind(subject.provider)
        .execute(db)
        .await?;
    Ok(())
}

pub async fn is_active_owner(
    db: &mut PgConnection,
    subject: &super::Identity,
    business: Uuid,
) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT EXISTS (
 SELECT FROM memberships m JOIN users u ON u.id=m.user_id
 WHERE u.auth_provider=identity_provider() AND u.provider_subject=$1 AND m.business_id=$2
 AND m.status='active' AND m.role='owner')",
    )
    .bind(&subject.uid)
    .bind(business)
    .fetch_one(db)
    .await
}

pub async fn restricted(pool: &sqlx::PgPool) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar("SELECT NOT rolsuper AND NOT rolbypassrls
 AND NOT EXISTS (SELECT FROM pg_class WHERE relname IN ('users','memberships','products','businesses','audit_events','orders','order_items','outbox_events')
 AND pg_has_role(current_user,relowner,'MEMBER'))
 FROM pg_roles WHERE rolname=current_user").fetch_one(pool).await
}
