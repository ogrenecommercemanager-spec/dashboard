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
        WHERE m.user_id=$1 AND m.role IN ('owner','employee','admin','catalog_only') AND m.status='active' AND NOT b.local_demo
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

pub async fn issue(db: &mut PgConnection, actor: Uuid) -> sqlx::Result<Option<Uuid>> {
    sqlx::query_scalar(
        "INSERT INTO verification_challenges(user_id)
        SELECT $1 WHERE (SELECT count(*) FROM verification_challenges
        WHERE user_id=$1 AND created_at>now()-interval '1 minute') < 3 RETURNING id",
    )
    .bind(actor)
    .fetch_optional(db)
    .await
}

pub async fn consume(db: &mut PgConnection, actor: Uuid, ticket: Uuid) -> sqlx::Result<bool> {
    Ok(sqlx::query(
        "UPDATE verification_challenges SET used_at=now()
        WHERE user_id=$1 AND id=$2 AND used_at IS NULL AND created_at>now()-interval '10 minutes'",
    )
    .bind(actor)
    .bind(ticket)
    .execute(db)
    .await?
    .rows_affected()
        == 1)
}

pub async fn initialize(db: &mut PgConnection, business: Uuid, ticket: Uuid) -> sqlx::Result<()> {
    sqlx::query("INSERT INTO onboarding_sessions(business_id,challenge_id) VALUES($1,$2)")
        .bind(business)
        .bind(ticket)
        .execute(db)
        .await?;
    Ok(())
}

pub async fn event(
    db: &mut PgConnection,
    business: Uuid,
    request: Uuid,
    step: &str,
    version: i32,
) -> sqlx::Result<()> {
    sqlx::query("INSERT INTO onboarding_step_events(business_id,request_id,step,version) VALUES($1,$2,$3,$4)")
        .bind(business).bind(request).bind(step).bind(version).execute(db).await?;
    Ok(())
}

pub async fn session(
    db: &mut PgConnection,
    business: Uuid,
) -> sqlx::Result<Option<super::service::Progress>> {
    sqlx::query_as(
        "SELECT business_id,challenge_id,current_step,version,timezone,reference,last_error
        FROM onboarding_sessions WHERE business_id=$1 FOR UPDATE",
    )
    .bind(business)
    .fetch_optional(db)
    .await
}

pub async fn profile(
    db: &mut PgConnection,
    business: Uuid,
    input: &super::Profile,
) -> sqlx::Result<()> {
    sqlx::query(
        "UPDATE onboarding_sessions SET timezone=$2,reference=$3,current_step='catalog',
        version=version+1,last_error=NULL,updated_at=now() WHERE business_id=$1",
    )
    .bind(business)
    .bind(&input.timezone)
    .bind(&input.reference)
    .execute(db)
    .await?;
    Ok(())
}

use super::drafts::{Command, Draft};
pub async fn draft(
    db: &mut PgConnection,
    b: Uuid,
    id: Option<Uuid>,
) -> sqlx::Result<Option<Draft>> {
    sqlx::query_as(
        "SELECT id,brief,generator,suggestion,status,approved_name,description,price,stock,
    (SELECT count(*)::int FROM generation_usage WHERE business_id=$1) used
    FROM catalog_drafts WHERE business_id=$1 AND ($2::uuid IS NULL OR id=$2)
    ORDER BY created_at DESC LIMIT 1",
    )
    .bind(b)
    .bind(id)
    .fetch_optional(db)
    .await
}
pub async fn reserve(db: &mut PgConnection, b: Uuid, actor: Uuid) -> sqlx::Result<bool> {
    sqlx::query("INSERT INTO generation_allowances(actor_id) VALUES($1) ON CONFLICT DO NOTHING")
        .bind(actor)
        .execute(&mut *db)
        .await?;
    Ok(sqlx::query(
        "UPDATE generation_allowances SET used=used+1 WHERE actor_id=$1 AND used<4 AND
    (SELECT count(*) FROM generation_usage WHERE business_id=$2)<2",
    )
    .bind(actor)
    .bind(b)
    .execute(db)
    .await?
    .rows_affected()
        == 1)
}
pub async fn save_draft(
    db: &mut PgConnection,
    b: Uuid,
    actor: Uuid,
    c: &Command,
    bytes: &[u8],
    suggestion: &str,
) -> sqlx::Result<()> {
    sqlx::query("INSERT INTO catalog_drafts(business_id,id,source,brief,generator,suggestion) VALUES($1,$2,$3,$4,$5,$6)")
    .bind(b).bind(c.id).bind(bytes).bind(&c.brief).bind(if c.action=="manual"{"manual"}else{"mock-v1"}).bind(suggestion).execute(&mut *db).await?;
    if c.action != "manual" {
        sqlx::query("INSERT INTO generation_usage(business_id,draft_id,actor_id) VALUES($1,$2,$3)")
            .bind(b)
            .bind(c.id)
            .bind(actor)
            .execute(db)
            .await?;
    }
    Ok(())
}
pub async fn decide(
    db: &mut PgConnection,
    b: Uuid,
    c: &Command,
    product: Option<Uuid>,
) -> sqlx::Result<()> {
    sqlx::query("UPDATE catalog_drafts SET status=$3,product_id=$4,approved_name=$5,description=$6,price=$7,stock=$8 WHERE business_id=$1 AND id=$2")
    .bind(b).bind(c.id).bind(if product.is_some(){"published"}else{"rejected"}).bind(product).bind(&c.name).bind(&c.description).bind(c.price).bind(c.stock).execute(&mut *db).await?;
    if product.is_some() {
        sqlx::query("UPDATE onboarding_sessions SET current_step='preview',version=3,updated_at=now() WHERE business_id=$1").bind(b).execute(db).await?;
    }
    Ok(())
}

use super::launch::{Checklist, Settings};
pub async fn guided(db: &mut PgConnection, b: Uuid) -> sqlx::Result<bool> {
    sqlx::query_scalar("SELECT EXISTS(SELECT FROM onboarding_sessions WHERE business_id=$1)")
        .bind(b)
        .fetch_one(db)
        .await
}
pub async fn settings(db: &mut PgConnection, b: Uuid, s: &Settings) -> sqlx::Result<()> {
    sqlx::query("UPDATE onboarding_sessions SET legal_confirmed=$2,contact=$3,tax_confirmed=$4,shipping_minor=$5,updated_at=now() WHERE business_id=$1")
    .bind(b).bind(s.legal).bind(&s.contact).bind(s.tax).bind(s.shipping).execute(db).await?;
    Ok(())
}
pub async fn checklist(db: &mut PgConnection, b: Uuid) -> sqlx::Result<Checklist> {
    sqlx::query_as("SELECT s.legal_confirmed AS legal,s.contact,s.tax_confirmed AS tax,s.shipping_minor AS shipping,
    s.launched_at IS NOT NULL AS launched,
    EXISTS(SELECT FROM stripe_accounts WHERE business_id=$1 AND state='ready' AND checked_at>clock_timestamp()-interval '15 minutes' AND NOT payout_hold($1)) AS stripe,
    EXISTS(SELECT FROM catalog_drafts d JOIN products p ON p.id=d.product_id AND p.business_id=d.business_id
    WHERE d.business_id=$1 AND d.status='published' AND d.stock>0 AND p.unit_price_minor>0 AND p.currency='USD') AS inventory,
    COALESCE((SELECT r.hostname FROM domain_records r JOIN storefronts f USING(business_id) WHERE f.business_id=$1
      AND f.primary_domain=r.hostname AND r.claimed AND r.state->>'verified'='true' AND r.state->>'routed'='true'),'') AS domain,
    f.status='ready' AS preview,
    (SELECT payment_id FROM onboarding_rehearsals WHERE business_id=$1) AS rehearsal_payment,
    (SELECT correlation_id FROM provisioning_operations WHERE business_id=$1) AS preview_request,
    (SELECT attempts FROM provisioning_operations WHERE business_id=$1) AS preview_attempts
    FROM onboarding_sessions s JOIN storefronts f USING(business_id) WHERE s.business_id=$1")
    .bind(b).fetch_one(db).await
}
pub async fn launch(db: &mut PgConnection, b: Uuid, request: Uuid) -> sqlx::Result<()> {
    if sqlx::query("UPDATE onboarding_sessions SET launched_at=now(),current_step='pilot',version=5,updated_at=now()
    WHERE business_id=$1 AND current_step='launch' AND launched_at IS NULL").bind(b).execute(&mut *db).await?.rows_affected()==1{
        event(db,b,request,"launch",5).await?;
    }
    Ok(())
}

pub async fn first_item(db: &mut PgConnection, b: Uuid) -> sqlx::Result<(Uuid, i32)> {
    sqlx::query_as("SELECT d.id,p.unit_price_minor FROM catalog_drafts d JOIN products p ON p.business_id=d.business_id AND p.id=d.product_id
        WHERE d.business_id=$1 AND d.status='published' AND d.stock>0 FOR UPDATE OF p,d")
        .bind(b).fetch_one(db).await
}
pub async fn save_rehearsal(
    db: &mut PgConnection,
    b: Uuid,
    order: Uuid,
    payment: Uuid,
    amount: i32,
    request: Uuid,
) -> sqlx::Result<()> {
    sqlx::query("INSERT INTO onboarding_rehearsals(business_id,order_id,payment_id,amount_minor) VALUES($1,$2,$3,$4)")
        .bind(b).bind(order).bind(payment).bind(amount).execute(&mut *db).await?;
    sqlx::query("UPDATE onboarding_sessions SET current_step='rehearsed',version=6,updated_at=now() WHERE business_id=$1 AND current_step='pilot'")
        .bind(b).execute(&mut *db).await?;
    event(db, b, request, "rehearsal", 6).await
}
