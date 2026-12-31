use super::service::Invitation;
use sqlx::PgConnection;
use uuid::Uuid;

pub async fn list(db: &mut PgConnection, business: Uuid) -> sqlx::Result<Vec<Invitation>> {
    sqlx::query_as("SELECT id,email,role,
 CASE WHEN accepted_at IS NOT NULL THEN 'accepted' WHEN cancelled_at IS NOT NULL THEN 'cancelled' WHEN expires_at<=now() THEN 'expired' ELSE 'pending' END AS status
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
 AND accepted_at IS NULL AND cancelled_at IS NULL AND expires_at>statement_timestamp()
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
    .await
    .inspect_err(|_| crate::telemetry::failure("audit"))?;
    Ok(())
}

// Serialize staff changes and invitation issuance within a business. Acquire
// before checking the actor so a waiting admin sees a committed downgrade.
pub async fn lock_team(db: &mut PgConnection, business: Uuid) -> sqlx::Result<()> {
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 33))")
        .bind(business.to_string())
        .execute(db)
        .await?;
    Ok(())
}
pub async fn directory(db: &mut PgConnection, business: Uuid) -> sqlx::Result<()> {
    sqlx::query(
        "SELECT set_config('app.staff_directory',$1,true)
 WHERE staff_role($2,'{owner,admin}')",
    )
    .bind(business.to_string())
    .bind(business)
    .fetch_one(db)
    .await?;
    Ok(())
}

pub async fn members(
    db: &mut PgConnection,
    business: Uuid,
    target: Option<Uuid>,
) -> sqlx::Result<Vec<super::service::Member>> {
    sqlx::query_as(
        "SELECT m.id,i.email,m.role,m.status FROM memberships m
 JOIN invitations i ON i.accepted_by=m.user_id AND i.business_id=m.business_id
 WHERE m.business_id=$1 AND m.status='active' AND m.role IN ('admin','employee','catalog_only')
 AND ($2::uuid IS NULL OR m.id=$2) ORDER BY i.email,m.id",
    )
    .bind(business)
    .bind(target)
    .fetch_all(db)
    .await
}

pub async fn change(
    db: &mut PgConnection,
    business: Uuid,
    actor: Uuid,
    member: &super::service::Member,
    action: &str,
    request: Uuid,
) -> sqlx::Result<()> {
    sqlx::query(
        "UPDATE memberships SET role=$3,status=$4 WHERE business_id=$1 AND id=$2
 AND user_id<>$5 AND status='active' AND role IN ('admin','employee','catalog_only') RETURNING id",
    )
    .bind(business)
    .bind(member.id)
    .bind(&member.role)
    .bind(&member.status)
    .bind(actor)
    .fetch_one(&mut *db)
    .await?;
    sqlx::query(
        "INSERT INTO audit_events(actor_id,business_id,membership_id,action,request_id)
 VALUES($1,$2,$3,$4,$5)",
    )
    .bind(actor)
    .bind(business)
    .bind(member.id)
    .bind(action)
    .bind(request)
    .execute(db)
    .await
    .inspect_err(|_| crate::telemetry::failure("audit"))?;
    Ok(())
}

pub async fn owners(
    db: &mut PgConnection,
    b: Uuid,
) -> sqlx::Result<Vec<super::service::Candidate>> {
    directory(db, b).await?;
    sqlx::query("SELECT set_config('app.owner_directory',$1,true)")
        .bind(b.to_string())
        .execute(&mut *db)
        .await?;
    sqlx::query_as(
        "SELECT m.id,coalesce(i.email,'Founding owner') AS label,m.role,
 CASE WHEN b.primary_owner_id=m.user_id THEN 'primary' ELSE 'member' END AS designation,
 CASE WHEN u.id IS NULL THEN 'other' ELSE 'self' END AS relation
 FROM memberships m JOIN businesses b ON b.id=m.business_id
 LEFT JOIN users u ON u.id=m.user_id
 LEFT JOIN invitations i ON i.business_id=m.business_id AND i.accepted_by=m.user_id
 WHERE m.business_id=$1 AND m.role IN ('admin','owner') AND m.status='active' ORDER BY m.id",
    )
    .bind(b)
    .fetch_all(db)
    .await
}
async fn log_member(
    db: &mut PgConnection,
    b: Uuid,
    actor: Uuid,
    id: Uuid,
    action: &str,
    request: Uuid,
) -> sqlx::Result<()> {
    sqlx::query("INSERT INTO audit_events(actor_id,business_id,membership_id,action,request_id) VALUES($1,$2,$3,$4,$5)").bind(actor).bind(b).bind(id).bind(action).bind(request).execute(db).await.inspect_err(|_|crate::telemetry::failure("audit"))?;
    Ok(())
}
pub async fn appoint(
    db: &mut PgConnection,
    b: Uuid,
    actor: Uuid,
    id: Uuid,
    transfer: bool,
    request: Uuid,
) -> sqlx::Result<()> {
    sqlx::query("UPDATE memberships SET role='owner' WHERE business_id=$1 AND id=$2 AND role='admin' AND status='active'").bind(b).bind(id).execute(&mut *db).await?;
    if transfer {
        sqlx::query("UPDATE businesses SET primary_owner_id=(SELECT user_id FROM memberships WHERE business_id=$1 AND id=$2 AND status='active' AND role='owner') WHERE id=$1 AND primary_owner_id=$3 RETURNING id")
 .bind(b).bind(id).bind(actor).fetch_one(&mut *db).await?;
    }
    log_member(
        db,
        b,
        actor,
        id,
        if transfer {
            "owner.transferred"
        } else {
            "owner.added"
        },
        request,
    )
    .await
}
pub async fn active_stores(db: &mut PgConnection, actor: Uuid) -> sqlx::Result<Vec<Uuid>> {
    sqlx::query_scalar("SELECT business_id FROM memberships WHERE user_id=$1 AND status='active' ORDER BY business_id").bind(actor).fetch_all(db).await
}
pub async fn departing(
    db: &mut PgConnection,
    b: Uuid,
    actor: Uuid,
) -> sqlx::Result<Option<(Uuid, bool)>> {
    sqlx::query_as("SELECT m.id,b.primary_owner_id=m.user_id FROM memberships m JOIN businesses b ON b.id=m.business_id WHERE m.business_id=$1 AND m.user_id=$2 AND m.status='active'").bind(b).bind(actor).fetch_optional(db).await
}
pub async fn leave(
    db: &mut PgConnection,
    b: Uuid,
    actor: Uuid,
    id: Uuid,
    request: Uuid,
) -> sqlx::Result<()> {
    log_member(db, b, actor, id, "account.closed", request).await?;
    sqlx::query("SELECT set_config('app.closing','yes',true)")
        .execute(&mut *db)
        .await?;
    sqlx::query("UPDATE memberships SET status='revoked' WHERE business_id=$1 AND user_id=$2 AND id=$3 AND status='active' RETURNING id").bind(b).bind(actor).bind(id).fetch_one(db).await?;
    Ok(())
}
pub async fn close(db: &mut PgConnection, actor: Uuid, request: Uuid) -> sqlx::Result<()> {
    sqlx::query("UPDATE users SET closed_at=statement_timestamp(),closed_request_id=$2 WHERE id=$1 AND closed_at IS NULL AND NOT EXISTS(SELECT FROM memberships WHERE user_id=$1 AND status='active') RETURNING id").bind(actor).bind(request).fetch_one(db).await?;
    Ok(())
}
