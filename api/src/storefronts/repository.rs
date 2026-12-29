use sqlx::PgConnection;
use uuid::Uuid;

#[derive(sqlx::FromRow, serde::Serialize)]
pub(super) struct Record {
    pub business_id: Uuid,
    pub repo_id: Uuid,
    pub starter_version: String,
    pub preview_domain: String,
    pub status: String,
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
