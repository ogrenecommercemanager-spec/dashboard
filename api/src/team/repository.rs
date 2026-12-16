use super::service::Invitation;
use sqlx::PgConnection;
use uuid::Uuid;

pub async fn list(db: &mut PgConnection, business: Uuid) -> sqlx::Result<Vec<Invitation>> {
    sqlx::query_as("SELECT id,email,role,
 CASE WHEN accepted_at IS NOT NULL THEN 'accepted' WHEN expires_at<=now() THEN 'expired' ELSE 'pending' END AS status
 FROM invitations WHERE business_id=$1 ORDER BY created_at DESC,id")
 .bind(business).fetch_all(db).await
}

pub async fn issue(
    db: &mut PgConnection,
    business: Uuid,
    actor: Uuid,
    email: &str,
    role: &str,
    code: Uuid,
) -> sqlx::Result<Uuid> {
    let id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO invitations(id,business_id,invited_by,email,role,code_hash)
 VALUES($1,$2,$3,$4,$5,sha256(convert_to($6,'UTF8')))",
    )
    .bind(id)
    .bind(business)
    .bind(actor)
    .bind(email)
    .bind(role)
    .bind(code.to_string())
    .execute(db)
    .await?;
    Ok(id)
}
pub async fn consume(
    db: &mut PgConnection,
    actor: Uuid,
    email: &str,
    code: Uuid,
) -> sqlx::Result<Option<(Uuid, Uuid)>> {
    sqlx::query(
        "SELECT set_config('app.verified_email',$1,true),set_config('app.invitation',$2,true)",
    )
    .bind(email)
    .bind(code.to_string())
    .execute(&mut *db)
    .await?;
    sqlx::query_as(
        "UPDATE invitations SET accepted_at=statement_timestamp(),accepted_by=$1
 WHERE code_hash=sha256(convert_to($2,'UTF8')) AND email=$3 AND invited_by<>$1
 AND accepted_at IS NULL AND expires_at>statement_timestamp()
 RETURNING id,business_id",
    )
    .bind(actor)
    .bind(code.to_string())
    .bind(email)
    .fetch_optional(db)
    .await
}
pub async fn audit(
    db: &mut PgConnection,
    actor: Uuid,
    business: Uuid,
    invite: Uuid,
    action: &str,
    request: Uuid,
) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO audit_events(actor_id,business_id,invitation_id,action,request_id)
 VALUES($1,$2,$3,$4,$5)",
    )
    .bind(actor)
    .bind(business)
    .bind(invite)
    .bind(action)
    .bind(request)
    .execute(db)
    .await?;
    Ok(())
}
