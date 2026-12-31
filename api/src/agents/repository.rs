use super::service::{Activity, Grant, State};
use crate::tenancy::{self, Context};
use sha2::{Digest, Sha256};
use sqlx::PgConnection;
use uuid::Uuid;

// The lock serializes issuance, pause, revocation and budget consumption.
// An agent cannot race a committed pause by using an older client snapshot.
pub async fn lock(db: &mut PgConnection, business: Uuid) -> sqlx::Result<()> {
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1,34))")
        .bind(business.to_string())
        .execute(db)
        .await?;
    Ok(())
}
pub async fn owner(db: &mut PgConnection, ctx: &Context) -> sqlx::Result<Option<(Uuid, Uuid)>> {
    tenancy::set_context(db, &ctx.subject, ctx.business).await?;
    if !tenancy::allowed(db, &ctx.subject, ctx.business, "agents.manage").await? {
        return Ok(None);
    }
    sqlx::query_as(
        "SELECT m.user_id,m.id FROM memberships m JOIN users u ON u.id=m.user_id
 WHERE m.business_id=$1 AND m.role='owner' AND m.status='active'",
    )
    .bind(ctx.business)
    .fetch_optional(db)
    .await
}
pub async fn mode(db: &mut PgConnection, business: Uuid) -> sqlx::Result<Option<String>> {
    sqlx::query_scalar("SELECT mode FROM agent_controls WHERE business_id=$1")
        .bind(business)
        .fetch_optional(db)
        .await
}
pub async fn set_mode(db: &mut PgConnection, business: Uuid, value: &str) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO agent_controls(business_id,mode) VALUES($1,$2)
 ON CONFLICT(business_id) DO UPDATE SET mode=excluded.mode",
    )
    .bind(business)
    .bind(value)
    .execute(db)
    .await?;
    Ok(())
}
pub async fn state(db: &mut PgConnection, business: Uuid) -> sqlx::Result<State> {
    let mode = mode(db, business)
        .await?
        .unwrap_or_else(|| "enabled".into());
    let grants=sqlx::query_as::<_,Grant>(
 "SELECT g.id,g.product_id,g.scope,to_char(g.expires_at AT TIME ZONE 'UTC','YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"') expires_at,
 CASE WHEN g.revoked_at IS NOT NULL THEN 'revoked' WHEN g.expires_at<=clock_timestamp() THEN 'expired'
 WHEN count(e.slot)>=3 THEN 'exhausted' ELSE 'active' END status,
 3-count(e.slot)::int AS remaining
 FROM delegated_agent_grants g LEFT JOIN agent_events e ON e.grant_id=g.id
 WHERE g.business_id=$1 GROUP BY g.id ORDER BY g.created_at DESC")
 .bind(business).fetch_all(&mut *db).await?;
    let activity = sqlx::query_as::<_, Activity>(
        "SELECT id,action,request_id,grant_id,product_id,description,
 to_char(created_at AT TIME ZONE 'UTC','YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"') created_at
 FROM agent_events WHERE business_id=$1 ORDER BY created_at DESC,id LIMIT 20",
    )
    .bind(business)
    .fetch_all(db)
    .await?;
    Ok(State {
        mode,
        grants,
        activity,
    })
}
pub struct Source {
    pub actor: Uuid,
    pub membership: Uuid,
}
pub async fn issue(
    db: &mut PgConnection,
    business: Uuid,
    source: &Source,
    id: Uuid,
    product: Uuid,
    token: &str,
) -> sqlx::Result<bool> {
    let result = sqlx::query(
        "INSERT INTO delegated_agent_grants
 (id,business_id,product_id,membership_id,granted_by,token_hash)
 SELECT $1,$2,p.id,$4,$5,$6 FROM products p WHERE p.business_id=$2 AND p.id=$3",
    )
    .bind(id)
    .bind(business)
    .bind(product)
    .bind(source.membership)
    .bind(source.actor)
    .bind(Sha256::digest(token.as_bytes()).to_vec())
    .execute(db)
    .await?;
    Ok(result.rows_affected() == 1)
}
pub async fn revoke(db: &mut PgConnection, business: Uuid, id: Uuid) -> sqlx::Result<Option<Uuid>> {
    sqlx::query_scalar(
        "UPDATE delegated_agent_grants SET revoked_at=statement_timestamp()
 WHERE business_id=$1 AND id=$2 AND revoked_at IS NULL RETURNING product_id",
    )
    .bind(business)
    .bind(id)
    .fetch_optional(db)
    .await
}
pub async fn authorize(
    db: &mut PgConnection,
    business: Uuid,
    product: Uuid,
    token: &str,
) -> sqlx::Result<Option<(Uuid, Uuid, i32)>> {
    // The raw credential never enters SQL. Do not set a user subject for an agent.
    sqlx::query(
        "SELECT set_config('app.provider','agent',true),set_config('app.subject','',true),
 set_config('app.business_id',$1,true),set_config('app.agent_digest',$2,true)",
    )
    .bind(business.to_string())
    .bind(format!("{:x}", Sha256::digest(token.as_bytes())))
    .execute(&mut *db)
    .await?;
    sqlx::query_as(
        "SELECT g.id,g.granted_by,count(e.slot)::int
 FROM delegated_agent_grants g JOIN agent_controls c ON c.business_id=g.business_id
 LEFT JOIN agent_events e ON e.grant_id=g.id
 WHERE g.business_id=$1 AND g.product_id=$2 AND c.mode='enabled'
 AND g.token_hash=decode(current_setting('app.agent_digest'),'hex')
 AND g.scope='description.draft' AND g.revoked_at IS NULL AND g.expires_at>clock_timestamp()
 AND g.source_role='owner' AND g.source_status='active' GROUP BY g.id",
    )
    .bind(business)
    .bind(product)
    .fetch_optional(db)
    .await
}

pub struct Event<'a> {
    pub business: Uuid,
    pub actor: Uuid,
    pub request: Uuid,
    pub action: &'a str,
    pub target: Option<(Uuid, Uuid)>,
    pub draft: Option<(&'a str, i32)>,
}
pub async fn record(db: &mut PgConnection, event: Event<'_>) -> sqlx::Result<Uuid> {
    let id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO agent_events
 (id,business_id,actor_id,request_id,action,grant_id,product_id,description,slot)
 VALUES($1,$2,$3,$4,$5,$6,$7,$8,$9)",
    )
    .bind(id)
    .bind(event.business)
    .bind(event.actor)
    .bind(event.request)
    .bind(event.action)
    .bind(event.target.map(|t| t.0))
    .bind(event.target.map(|t| t.1))
    .bind(event.draft.map(|d| d.0))
    .bind(event.draft.map(|d| d.1))
    .execute(db)
    .await
    .inspect_err(|_| crate::telemetry::failure("audit"))?;
    Ok(id)
}

// Read the most recent immutable draft per product. Prior copy is always local simulation data.
pub async fn reviews(
    db: &mut PgConnection,
    business: Uuid,
    product: Option<Uuid>,
) -> sqlx::Result<Vec<super::service::Review>> {
    sqlx::query_as(
        "WITH latest AS (
           SELECT DISTINCT ON (product_id) * FROM agent_events
           WHERE business_id=$1 AND action='draft.saved' AND ($2::uuid IS NULL OR product_id=$2)
           ORDER BY product_id,created_at DESC,id DESC
         )
         SELECT e.id revision,e.product_id,p.name product_name,
           coalesce(r.product_version,p.version) product_version,e.grant_id,e.description proposed_copy,
           coalesce(r.previous_copy,prior.description,'') previous_copy,
           r.reviewer,r.request_id,r.decision,
           c.mode='enabled' AND g.source_role='owner' AND g.source_status='active'
             AND g.scope='description.draft' AND g.revoked_at IS NULL AND g.expires_at>clock_timestamp() available,
           EXISTS(SELECT FROM agent_reviews used WHERE used.business_id=$1
             AND used.grant_id=e.grant_id AND used.simulated_dispatch) spent
         FROM latest e JOIN products p ON p.id=e.product_id AND p.business_id=e.business_id
         JOIN delegated_agent_grants g ON g.id=e.grant_id AND g.business_id=e.business_id
         JOIN agent_controls c ON c.business_id=e.business_id
         LEFT JOIN agent_reviews r ON r.business_id=e.business_id AND r.revision=e.id
         LEFT JOIN LATERAL (
           SELECT a.description FROM agent_reviews old JOIN agent_events a ON a.id=old.revision
           WHERE old.business_id=e.business_id AND old.product_id=e.product_id AND old.simulated_dispatch
           ORDER BY old.decided_at DESC LIMIT 1
         ) prior ON true ORDER BY e.created_at DESC,e.id DESC")
        .bind(business).bind(product).fetch_all(db).await
}

pub async fn lock_review_product(
    db: &mut PgConnection,
    business: Uuid,
    product: Uuid,
) -> sqlx::Result<()> {
    sqlx::query("SELECT id FROM products WHERE business_id=$1 AND id=$2 FOR SHARE")
        .bind(business)
        .bind(product)
        .fetch_optional(db)
        .await?;
    Ok(())
}

pub async fn record_review(
    db: &mut PgConnection,
    ctx: &Context,
    actor: Uuid,
    review: &super::service::Review,
    decision: &str,
) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO agent_reviews(business_id,revision,grant_id,product_id,product_version,
        reviewer,request_id,decision,previous_copy) VALUES($1,$2,$3,$4,$5,$6,$7,$8,$9)",
    )
    .bind(ctx.business)
    .bind(review.revision)
    .bind(review.grant_id)
    .bind(review.product_id)
    .bind(review.product_version)
    .bind(actor)
    .bind(ctx.request_id)
    .bind(decision)
    .bind(&review.previous_copy)
    .execute(db)
    .await?;
    Ok(())
}
