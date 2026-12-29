use super::model::Domain;
use sqlx::{types::Json, PgConnection};
use std::collections::BTreeMap;
use uuid::Uuid;

pub(super) async fn lock(db: &mut PgConnection, id: Uuid) -> sqlx::Result<Option<Option<String>>> {
    sqlx::query_scalar(
        "SELECT primary_domain FROM storefronts WHERE business_id=$1 AND status='ready' FOR UPDATE",
    )
    .bind(id)
    .fetch_optional(db)
    .await
}
pub(super) async fn load(
    db: &mut PgConnection,
    id: Uuid,
) -> sqlx::Result<BTreeMap<String, Domain>> {
    let rows: Vec<(String, Json<Domain>)> =
        sqlx::query_as("SELECT hostname,state FROM domain_records WHERE business_id=$1")
            .bind(id)
            .fetch_all(db)
            .await?;
    Ok(rows
        .into_iter()
        .map(|(name, Json(data))| (name, data))
        .collect())
}
pub(super) async fn save(
    db: &mut PgConnection,
    id: Uuid,
    host: &str,
    d: &Domain,
    claimed: bool,
    primary: Option<&str>,
) -> sqlx::Result<()> {
    sqlx::query("INSERT INTO domain_records(business_id,hostname,state,claimed) VALUES ($1,$2,$3,$4)
       ON CONFLICT (business_id,hostname) DO UPDATE SET state=excluded.state,claimed=excluded.claimed,updated_at=now()")
        .bind(id).bind(host).bind(Json(d)).bind(claimed).execute(&mut *db).await?;
    sqlx::query("UPDATE storefronts SET primary_domain=$2 WHERE business_id=$1 AND primary_domain IS DISTINCT FROM $2")
        .bind(id).bind(primary).execute(db).await?;
    Ok(())
}
