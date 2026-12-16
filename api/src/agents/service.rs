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
}
