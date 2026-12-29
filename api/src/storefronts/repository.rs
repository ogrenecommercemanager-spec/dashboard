use sqlx::PgConnection;
use uuid::Uuid;

#[derive(sqlx::FromRow, serde::Serialize)]
pub(super) struct Record {
    pub business_id: Uuid,
    pub repo_id: Uuid,
    pub starter_version: String,
    pub preview_domain: String,
    pub status: String,
    #[sqlx(default)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub access: Option<String>,
}

pub(super) async fn reserve(
    db: &mut PgConnection,
    business: Uuid,
    version: &str,
    domain: &str,
    request: Uuid,
) -> sqlx::Result<(Record, bool)> {
    // Only the successful insert or lease renewal may invoke the provider.
    let claimed = sqlx::query(
        "INSERT INTO storefronts(business_id,starter_version,preview_domain,request_id)
        VALUES ($1,$2,$3,$4) ON CONFLICT (business_id) DO UPDATE
        SET request_id=excluded.request_id,status='pending',updated_at=now()
        WHERE storefronts.status='failed' OR
        (storefronts.status='pending' AND storefronts.updated_at < now()-interval '90 seconds')",
    )
    .bind(business)
    .bind(version)
    .bind(domain)
    .bind(request)
    .execute(&mut *db)
    .await?
    .rows_affected()
        == 1;
    let record = sqlx::query_as(
        "SELECT business_id,repo_id,starter_version,preview_domain,status
        FROM storefronts WHERE business_id=$1",
    )
    .bind(business)
    .fetch_one(db)
    .await?;
    Ok((record, claimed))
}

pub(super) async fn finish(
    db: &mut PgConnection,
    business: Uuid,
    request: Uuid,
    status: &str,
) -> sqlx::Result<Record> {
    sqlx::query_as(
        "UPDATE storefronts SET status=$3, updated_at=now()
        WHERE business_id=$1 AND request_id=$2 AND status='pending'
        RETURNING business_id,repo_id,starter_version,preview_domain,status",
    )
    .bind(business)
    .bind(request)
    .bind(status)
    .fetch_one(db)
    .await
}

pub(super) async fn ready_repo(
    db: &mut PgConnection,
    business: Uuid,
) -> sqlx::Result<Option<Uuid>> {
    sqlx::query_scalar("SELECT repo_id FROM storefronts WHERE business_id=$1 AND status='ready'")
        .bind(business)
        .fetch_optional(db)
        .await
}

pub(super) async fn onboarding_alias(
    db: &mut PgConnection,
    b: Uuid,
) -> sqlx::Result<Option<String>> {
    sqlx::query_scalar("SELECT 'shop-'||d.id::text FROM catalog_drafts d JOIN onboarding_sessions s USING(business_id)
    WHERE d.business_id=$1 AND d.status='published' AND s.current_step IN ('preview','launch','pilot','rehearsed')")
    .bind(b).fetch_optional(db).await
}
pub(super) async fn dispatch(db: &mut PgConnection, r: &Record, request: Uuid) -> sqlx::Result<()> {
    sqlx::query("INSERT INTO provisioning_operations(business_id,repo_id,correlation_id)
    VALUES($1,$2,$3) ON CONFLICT(business_id) DO UPDATE SET attempts=provisioning_operations.attempts+1,
    correlation_id=excluded.correlation_id,updated_at=now()")
    .bind(r.business_id).bind(r.repo_id).bind(request).execute(&mut *db).await?;
    sqlx::query(
        "UPDATE onboarding_sessions SET last_error=NULL,updated_at=now() WHERE business_id=$1",
    )
    .bind(r.business_id)
    .execute(db)
    .await?;
    Ok(())
}
pub(super) async fn outcome(db: &mut PgConnection, r: &Record, request: Uuid) -> sqlx::Result<()> {
    if r.status == "ready" {
        let moved=sqlx::query("UPDATE onboarding_sessions SET current_step='launch',version=4,last_error=NULL,updated_at=now()
        WHERE business_id=$1 AND current_step='preview'").bind(r.business_id).execute(&mut *db).await?;
        if moved.rows_affected() == 1 {
            crate::onboarding::repository::event(db, r.business_id, request, "preview", 4).await?;
        }
    } else {
        sqlx::query("UPDATE onboarding_sessions SET last_error='PREVIEW_FAILED',updated_at=now() WHERE business_id=$1")
            .bind(r.business_id).execute(db).await?;
    }
    Ok(())
}
