use super::repository::{self as repo, Event, Source};
use crate::tenancy::Context;
use serde::Serialize;
use sqlx::{PgPool, Postgres, Transaction};
use uuid::Uuid;

#[derive(Serialize, sqlx::FromRow)]
pub struct Grant {
    id: Uuid,
    product_id: Uuid,
    scope: String,
    expires_at: String,
    status: String,
    remaining: i32,
}
#[derive(Serialize, sqlx::FromRow)]
pub struct Activity {
    id: Uuid,
    action: String,
    request_id: Uuid,
    created_at: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    grant_id: Option<Uuid>,
    #[serde(skip_serializing_if = "Option::is_none")]
    product_id: Option<Uuid>,
    #[serde(skip_serializing_if = "Option::is_none")]
    description: Option<String>,
}
#[derive(Serialize)]
pub struct State {
    pub mode: String,
    pub grants: Vec<Grant>,
    pub activity: Vec<Activity>,
}
#[derive(Debug)]
pub enum Failure {
    Invalid,
    Denied,
    Missing,
    Paused,
    Stale,
    Limit,
    Database(Option<String>),
}
impl From<sqlx::Error> for Failure {
    fn from(e: sqlx::Error) -> Self {
        Self::Database(
            e.as_database_error()
                .and_then(|d| d.code())
                .map(|c| c.into_owned()),
        )
    }
}
async fn owner(
    pool: &PgPool,
    ctx: &Context,
) -> Result<(Transaction<'static, Postgres>, Source), Failure> {
    let mut tx = crate::telemetry::begin(pool).await?;
    repo::lock(&mut tx, ctx.business).await?;
    let (actor, membership) = repo::owner(&mut tx, ctx).await?.ok_or(Failure::Denied)?;
    Ok((tx, Source { actor, membership }))
}
pub async fn state(pool: &PgPool, ctx: &Context) -> Result<State, Failure> {
    let (mut tx, _) = owner(pool, ctx).await?;
    let result = repo::state(&mut tx, ctx.business).await?;
    tx.commit().await?;
    Ok(result)
}
pub async fn grant(pool: &PgPool, ctx: &Context, product: Uuid) -> Result<(Uuid, String), Failure> {
    let (mut tx, source) = owner(pool, ctx).await?;
    match repo::mode(&mut tx, ctx.business).await?.as_deref() {
        None => repo::set_mode(&mut tx, ctx.business, "enabled").await?,
        Some("enabled") => (),
        _ => return Err(Failure::Paused),
    }
    let id = Uuid::new_v4();
    let token = format!("agt_{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple());
    if !repo::issue(&mut tx, ctx.business, &source, id, product, &token).await? {
        return Err(Failure::Missing);
    }
    repo::record(
        &mut tx,
        Event {
            business: ctx.business,
            actor: source.actor,
            request: ctx.request_id,
            action: "granted",
            target: Some((id, product)),
            draft: None,
        },
    )
    .await?;
    tx.commit().await?;
    crate::telemetry::target(id);
    Ok((id, token))
}
pub async fn revoke(pool: &PgPool, ctx: &Context, id: Uuid) -> Result<(), Failure> {
    let (mut tx, source) = owner(pool, ctx).await?;
    let product = repo::revoke(&mut tx, ctx.business, id)
        .await?
        .ok_or(Failure::Missing)?;
    repo::record(
        &mut tx,
        Event {
            business: ctx.business,
            actor: source.actor,
            request: ctx.request_id,
            action: "revoked",
            target: Some((id, product)),
            draft: None,
        },
    )
    .await?;
    tx.commit().await?;
    crate::telemetry::target(id);
    Ok(())
}
pub async fn mode(pool: &PgPool, ctx: &Context, value: &str) -> Result<(), Failure> {
    if !matches!(value, "enabled" | "paused") {
        return Err(Failure::Invalid);
    }
    let (mut tx, source) = owner(pool, ctx).await?;
    repo::set_mode(&mut tx, ctx.business, value).await?;
    repo::record(
        &mut tx,
        Event {
            business: ctx.business,
            actor: source.actor,
            request: ctx.request_id,
            action: value,
            target: None,
            draft: None,
        },
    )
    .await?;
    tx.commit().await?;
    Ok(())
}
pub async fn draft(
    pool: &PgPool,
    business: Uuid,
    request: Uuid,
    token: &str,
    product: Uuid,
    text: &str,
) -> Result<Uuid, Failure> {
    let description = text.trim();
    if description.is_empty() || text.chars().count() > 1000 || text.contains('\0') {
        return Err(Failure::Invalid);
    }
    let mut tx = crate::telemetry::begin(pool).await?;
    repo::lock(&mut tx, business).await?;
    let timer = crate::telemetry::stage(crate::telemetry::Stage::Policy);
    let (grant, actor, used) = repo::authorize(&mut tx, business, product, token)
        .await?
        .ok_or(Failure::Denied)?;
    drop(timer);
    crate::telemetry::agent(business, grant, actor);
    crate::telemetry::target(product);
    if used >= 3 {
        return Err(Failure::Limit);
    }
    let id = repo::record(
        &mut tx,
        Event {
            business,
            actor,
            request,
            action: "draft.saved",
            target: Some((grant, product)),
            draft: Some((description, used + 1)),
        },
    )
    .await?;
    tx.commit().await?;
    Ok(id)
}
const POLICY: &str = "description-preview-v1";

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Decision {
    pub product_id: Uuid,
    pub product_version: Uuid,
    pub revision: Uuid,
    pub policy: String,
    pub decision: String,
}

#[derive(Serialize, sqlx::FromRow)]
pub struct Review {
    pub revision: Uuid,
    pub product_id: Uuid,
    pub product_name: String,
    pub product_version: Uuid,
    pub grant_id: Uuid,
    pub previous_copy: String,
    pub proposed_copy: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reviewer: Option<Uuid>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub request_id: Option<Uuid>,
    #[serde(skip)]
    pub decision: Option<String>,
    #[serde(skip)]
    pub available: bool,
    #[serde(skip)]
    pub spent: bool,
    #[sqlx(skip)]
    pub status: String,
    #[sqlx(skip)]
    pub policy: String,
}

impl Review {
    fn present(mut self) -> Self {
        self.policy = POLICY.into();
        self.status = match self.decision.as_deref() {
            Some("approved") => "simulated",
            Some("rejected") => "rejected",
            None if self.spent => "budget_exhausted",
            None if self.available => "awaiting_approval",
            _ => "blocked",
        }
        .into();
        self
    }
}

pub async fn reviews(pool: &PgPool, ctx: &Context) -> Result<Vec<Review>, Failure> {
    let (mut tx, _) = owner(pool, ctx).await?;
    let rows = repo::reviews(&mut tx, ctx.business, None).await?;
    tx.commit().await?;
    Ok(rows.into_iter().map(Review::present).collect())
}

pub async fn decide(pool: &PgPool, ctx: &Context, input: Decision) -> Result<Review, Failure> {
    let (mut tx, source) = owner(pool, ctx).await?;
    if !matches!(input.decision.as_str(), "approved" | "rejected") {
        return Err(Failure::Invalid);
    }
    repo::lock_review_product(&mut tx, ctx.business, input.product_id).await?;
    let mut review = repo::reviews(&mut tx, ctx.business, Some(input.product_id))
        .await?
        .pop()
        .ok_or(Failure::Missing)?;
    if input.revision != review.revision
        || input.product_version != review.product_version
        || input.policy != POLICY
    {
        return Err(Failure::Stale);
    }
    if let Some(existing) = &review.decision {
        if *existing != input.decision || review.reviewer != Some(source.actor) {
            return Err(Failure::Stale);
        }
    } else {
        if input.decision == "approved" {
            if !review.available {
                return Err(Failure::Stale);
            }
            if review.spent {
                return Err(Failure::Limit);
            }
        }
        repo::record_review(&mut tx, ctx, source.actor, &review, &input.decision).await?;
        review.decision = Some(input.decision);
        review.request_id = Some(ctx.request_id);
        review.reviewer = Some(source.actor);
    }
    tx.commit().await?;
    crate::telemetry::target(review.revision);
    Ok(review.present())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::onboarding::service::create;
    use crate::tenancy::Identity;
    fn identity(name: &str) -> Identity {
        Identity {
            uid: name.to_owned(),
            email_verified: true,
            email: Some(format!("{name}@example.invalid")),
            provider: "firebase-emulator",
            request_id: Uuid::new_v4(),
        }
    }
    #[sqlx::test(migrations = "./migrations")]
    async fn delegation_limits_and_loss_of_authority(admin: PgPool) {
        sqlx::raw_sql(include_str!("../../local/runtime.sql"))
            .execute(&admin)
            .await
            .unwrap();
        let options = admin
            .connect_options()
            .as_ref()
            .clone()
            .username("platform_runtime")
            .password("local_runtime_only");
        let pool = sqlx::postgres::PgPoolOptions::new()
            .max_connections(2)
            .connect_with(options)
            .await
            .unwrap();
        let owner = identity("creator");
        let business = create(&pool, &owner, Uuid::new_v4(), "Studio")
            .await
            .unwrap()
            .id;
        let mut ctx = Context {
            subject: owner,
            business,
            request_id: Uuid::new_v4(),
        };

        let product = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO products(business_id,id,name,slug) VALUES ($1,$2,'Example','example')",
        )
        .bind(business)
        .bind(product)
        .execute(&admin)
        .await
        .unwrap();
        let (_, token) = grant(&pool, &ctx, product).await.unwrap();
        let save = || draft(&pool, business, Uuid::new_v4(), &token, product, "Example");
        let mut tx = pool.begin().await.unwrap();
        assert!(repo::authorize(&mut tx, business, product, &token)
            .await
            .unwrap()
            .is_some());
        assert_eq!(
            sqlx::query("UPDATE products SET name='Forbidden' WHERE id=$1")
                .bind(product)
                .execute(&mut *tx)
                .await
                .unwrap()
                .rows_affected(),
            0
        );
        tx.rollback().await.unwrap();
        save().await.unwrap();
        save().await.unwrap();
        let (a, b) = tokio::join!(save(), save());
        assert!(matches!(
            (a, b),
            (Ok(_), Err(Failure::Limit)) | (Err(Failure::Limit), Ok(_))
        ));
        ctx.request_id = Uuid::new_v4();
        let (id, short) = grant(&pool, &ctx, product).await.unwrap();
        sqlx::query(
            "UPDATE delegated_agent_grants SET expires_at=now()-interval '1 second' WHERE id=$1",
        )
        .bind(id)
        .execute(&admin)
        .await
        .unwrap();
        assert!(matches!(
            draft(&pool, business, Uuid::new_v4(), &short, product, "Expired").await,
            Err(Failure::Denied)
        ));
        ctx.request_id = Uuid::new_v4();
        let (id, active) = grant(&pool, &ctx, product).await.unwrap();
        let attempt = || draft(&pool, business, Uuid::new_v4(), &active, product, "Current");
        sqlx::query("REVOKE INSERT(grant_id) ON agent_events FROM platform_runtime")
            .execute(&admin)
            .await
            .unwrap();
        ctx.request_id = Uuid::new_v4();
        assert!(matches!(
            revoke(&pool, &ctx, id).await,
            Err(Failure::Database(_))
        ));
        sqlx::query("GRANT INSERT(grant_id) ON agent_events TO platform_runtime")
            .execute(&admin)
            .await
            .unwrap();
        attempt().await.unwrap();
        sqlx::query(include_str!("../../tests/transfer_fixture.sql"))
            .bind(business)
            .execute(&admin)
            .await
            .unwrap();
        for status in ["revoked", "active"] {
            sqlx::query("UPDATE memberships SET status=$1 WHERE business_id=$2 AND user_id=(SELECT created_by FROM businesses WHERE id=$2)")
                .bind(status)
                .bind(business)
                .execute(&admin)
                .await
                .unwrap();
            assert!(matches!(attempt().await, Err(Failure::Denied)));
        }
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn approval_is_scoped_current_and_replay_safe(admin: PgPool) {
        sqlx::raw_sql(include_str!("../../local/runtime.sql"))
            .execute(&admin)
            .await
            .unwrap();
        let options = admin
            .connect_options()
            .as_ref()
            .clone()
            .username("platform_runtime")
            .password("local_runtime_only");
        let pool = sqlx::postgres::PgPoolOptions::new()
            .max_connections(2)
            .connect_with(options)
            .await
            .unwrap();
        let business = create(&pool, &identity("creator"), Uuid::new_v4(), "Cedar")
            .await
            .unwrap()
            .id;
        let other = create(&pool, &identity("other"), Uuid::new_v4(), "Birch")
            .await
            .unwrap()
            .id;
        let owner = || Context {
            business,
            subject: identity("creator"),
            request_id: Uuid::new_v4(),
        };
        let foreign = Context {
            business: other,
            subject: identity("other"),
            request_id: Uuid::new_v4(),
        };
        let product = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO products(id,business_id,name,slug) VALUES($1,$2,'Candle','candle')",
        )
        .bind(product)
        .bind(business)
        .execute(&admin)
        .await
        .unwrap();
        let decision = |r: &Review, value: &str| Decision {
            revision: r.revision,
            product_id: product,
            product_version: r.product_version,
            policy: r.policy.clone(),
            decision: value.to_owned(),
        };
        let (id, token) = grant(&pool, &owner(), product).await.unwrap();
        draft(&pool, business, Uuid::new_v4(), &token, product, "First")
            .await
            .unwrap();
        let first = reviews(&pool, &owner()).await.unwrap().pop().unwrap();
        mode(&pool, &owner(), "paused").await.unwrap();
        assert!(matches!(
            decide(&pool, &owner(), decision(&first, "approved")).await,
            Err(Failure::Stale)
        ));
        mode(&pool, &owner(), "enabled").await.unwrap();
        sqlx::query(
            "UPDATE delegated_agent_grants SET expires_at=now()-interval '1 second' WHERE id=$1",
        )
        .bind(id)
        .execute(&admin)
        .await
        .unwrap();
        assert!(matches!(
            decide(&pool, &owner(), decision(&first, "approved")).await,
            Err(Failure::Stale)
        ));
        let rejected = decide(&pool, &owner(), decision(&first, "rejected"))
            .await
            .unwrap();
        assert_eq!(rejected.status, "rejected");
        let (_, token) = grant(&pool, &owner(), product).await.unwrap();
        draft(&pool, business, Uuid::new_v4(), &token, product, "Second")
            .await
            .unwrap();
        let second = reviews(&pool, &owner()).await.unwrap().pop().unwrap();
        assert!(matches!(
            decide(&pool, &foreign, decision(&second, "approved")).await,
            Err(Failure::Missing)
        ));
        sqlx::query("UPDATE products SET name='Changed' WHERE id=$1")
            .bind(product)
            .execute(&admin)
            .await
            .unwrap();
        assert!(matches!(
            decide(&pool, &owner(), decision(&second, "approved")).await,
            Err(Failure::Stale)
        ));
        let current = reviews(&pool, &owner()).await.unwrap().pop().unwrap();
        let (a, b) = (owner(), owner());
        let (left, right) = tokio::join!(
            decide(&pool, &a, decision(&current, "approved")),
            decide(&pool, &b, decision(&current, "approved"))
        );
        assert_eq!(left.unwrap().request_id, right.unwrap().request_id);
        let counts: (i64, i64) = sqlx::query_as(
            "SELECT count(*),count(*) FILTER(WHERE simulated_dispatch) FROM agent_reviews",
        )
        .fetch_one(&admin)
        .await
        .unwrap();
        assert_eq!(counts, (2, 1));
        let mut tx = pool.begin().await.unwrap();
        crate::tenancy::set_context(&mut tx, &foreign.subject, other)
            .await
            .unwrap();
        assert_eq!(
            sqlx::query_scalar::<_, i64>("SELECT count(*) FROM agent_reviews")
                .fetch_one(&mut *tx)
                .await
                .unwrap(),
            0
        );
        tx.rollback().await.unwrap();
        let (grant_id, token) = grant(&pool, &owner(), product).await.unwrap();
        draft(&pool, business, Uuid::new_v4(), &token, product, "Third")
            .await
            .unwrap();
        let third = reviews(&pool, &owner()).await.unwrap().pop().unwrap();
        revoke(&pool, &owner(), grant_id).await.unwrap();
        assert!(matches!(
            decide(&pool, &owner(), decision(&third, "approved")).await,
            Err(Failure::Stale)
        ));
        sqlx::query(include_str!("../../tests/transfer_fixture.sql"))
            .bind(business)
            .execute(&admin)
            .await
            .unwrap();
        sqlx::query("UPDATE memberships SET status='revoked' WHERE business_id=$1 AND user_id=(SELECT created_by FROM businesses WHERE id=$1)")
            .bind(business).execute(&admin).await.unwrap();
        assert!(matches!(
            decide(&pool, &owner(), decision(&third, "approved")).await,
            Err(Failure::Denied)
        ));
        assert!(matches!(
            reviews(&pool, &owner()).await,
            Err(Failure::Denied)
        ));
    }
}
