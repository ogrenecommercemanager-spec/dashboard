use super::repository;
use crate::tenancy::{self, Identity};
use sqlx::{PgPool, Postgres, Transaction};
use uuid::Uuid;

#[derive(serde::Serialize, sqlx::FromRow)]
pub struct Business {
    pub id: Uuid,
    pub name: String,
    pub role: String,
}
#[derive(Debug)]
pub enum Failure {
    Invalid,
    Conflict,
    Closed,
    Denied,
    Limited,
    Missing,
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
pub(super) async fn begin(
    pool: &PgPool,
    identity: &Identity,
    id: Uuid,
) -> Result<(Transaction<'static, Postgres>, Uuid), Failure> {
    let mut tx = crate::telemetry::begin(pool).await?;
    tenancy::set_context(&mut tx, identity, id).await?;
    repository::lock_identity(&mut tx).await?;
    let actor = repository::user(&mut tx).await?.ok_or(Failure::Closed)?;
    Ok((tx, actor))
}
pub async fn me(pool: &PgPool, identity: &Identity) -> Result<Uuid, Failure> {
    let (tx, actor) = begin(pool, identity, Uuid::nil()).await?;
    tx.commit().await?;
    Ok(actor)
}
pub async fn list(pool: &PgPool, identity: &Identity) -> Result<Vec<Business>, Failure> {
    let (mut tx, actor) = begin(pool, identity, Uuid::nil()).await?;
    let rows = repository::list(&mut tx, actor).await?;
    tx.commit().await?;
    Ok(rows)
}
pub async fn create(
    pool: &PgPool,
    identity: &Identity,
    key: Uuid,
    name: &str,
) -> Result<Business, Failure> {
    create_inner(pool, identity, key, name, None).await
}
async fn create_inner(
    pool: &PgPool,
    identity: &Identity,
    key: Uuid,
    name: &str,
    ticket: Option<Uuid>,
) -> Result<Business, Failure> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > 100 || name.chars().any(char::is_control) {
        return Err(Failure::Invalid);
    }
    let b = Business {
        id: Uuid::new_v4(),
        name: name.into(),
        role: "owner".into(),
    };
    let (mut tx, actor) = begin(pool, identity, b.id).await?;
    crate::telemetry::retry(key);
    let result = if repository::insert(&mut tx, actor, &b, key).await? {
        if let Some(ticket) = ticket {
            if !repository::consume(&mut tx, actor, ticket).await? {
                return Err(Failure::Denied);
            }
            repository::initialize(&mut tx, b.id, ticket).await?;
            repository::event(&mut tx, b.id, identity.request_id, "start", 1).await?;
        }
        repository::audit(&mut tx, actor, b.id, identity.request_id).await?;
        b
    } else {
        let old = repository::replay(&mut tx, actor, key)
            .await?
            .filter(|old| old.name == name)
            .ok_or(Failure::Conflict)?;
        if let Some(ticket) = ticket {
            tenancy::set_context(&mut tx, identity, old.id).await?;
            if repository::session(&mut tx, old.id)
                .await?
                .is_none_or(|s| s.challenge_id != ticket)
            {
                return Err(Failure::Conflict);
            }
        }
        old
    };
    tx.commit().await?;
    crate::telemetry::tenant(result.id, Some(result.name.clone()));
    Ok(result)
}

#[derive(serde::Serialize, sqlx::FromRow)]
pub struct Progress {
    business_id: Uuid,
    #[serde(skip)]
    challenge_id: Uuid,
    pub(super) current_step: String,
    version: i32,
    #[serde(skip_serializing_if = "Option::is_none")]
    timezone: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    reference: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    last_error: Option<String>,
}
pub(super) fn verified(user: &Identity) -> Result<(), Failure> {
    if !user.email_verified || user.email.is_none() {
        return Err(Failure::Denied);
    }
    Ok(())
}
pub async fn challenge(pool: &PgPool, user: &Identity) -> Result<Uuid, Failure> {
    verified(user)?;
    let (mut tx, actor) = begin(pool, user, Uuid::nil()).await?;
    let ticket = repository::issue(&mut tx, actor)
        .await?
        .ok_or(Failure::Limited)?;
    tx.commit().await?;
    Ok(ticket)
}
pub async fn start(
    pool: &PgPool,
    user: &Identity,
    key: Uuid,
    input: super::Start,
) -> Result<Business, Failure> {
    verified(user)?;
    if input.country != "US" {
        return Err(Failure::Invalid);
    }
    create_inner(pool, user, key, &input.name, Some(input.challenge_id)).await
}
pub async fn progress(
    pool: &PgPool,
    ctx: &tenancy::Context,
    change: Option<(String, super::Profile)>,
) -> Result<Progress, Failure> {
    verified(&ctx.subject)?;
    let id = ctx.business;
    let (mut tx, _) = begin(pool, &ctx.subject, id).await?;
    if !tenancy::allowed(&mut tx, &ctx.subject, id, "ownership.manage").await? {
        return Err(Failure::Denied);
    }
    let mut state = repository::session(&mut tx, id)
        .await?
        .ok_or(Failure::Missing)?;
    if let Some((step, input)) = change {
        if step != "profile" || input.version != 1 {
            return Err(Failure::Conflict);
        }
        if !matches!(
            input.timezone.as_str(),
            "America/New_York"
                | "America/Chicago"
                | "America/Denver"
                | "America/Los_Angeles"
                | "America/Phoenix"
                | "America/Anchorage"
                | "Pacific/Honolulu"
                | "UTC"
        ) || input.reference.chars().count() > 500
            || input.reference.chars().any(char::is_control)
        {
            return Err(Failure::Invalid);
        }
        if state.current_step == "profile" && state.version == input.version {
            repository::profile(&mut tx, id, &input).await?;
            repository::event(&mut tx, id, ctx.request_id, "profile", 2).await?;
            state = repository::session(&mut tx, id)
                .await?
                .ok_or(Failure::Missing)?;
        } else if state.timezone.as_ref() != Some(&input.timezone)
            || state.reference.as_ref() != Some(&input.reference)
        {
            return Err(Failure::Conflict);
        }
    }
    tx.commit().await?;
    Ok(state)
}

#[cfg(test)]
mod tests {
    use super::*;
    use sqlx::postgres::PgPoolOptions;

    #[sqlx::test(migrations = "./migrations")]
    async fn owner_retry_isolation_and_rollback(admin: PgPool) {
        sqlx::raw_sql(include_str!("../../local/runtime.sql"))
            .execute(&admin)
            .await
            .unwrap();
        sqlx::raw_sql(include_str!("../../local/fixtures.sql"))
            .execute(&admin)
            .await
            .unwrap();
        let options = admin
            .connect_options()
            .as_ref()
            .clone()
            .username("platform_runtime")
            .password("local_runtime_only");
        let pool = PgPoolOptions::new()
            .max_connections(1)
            .connect_with(options)
            .await
            .unwrap();
        let user = Identity {
            email: None,
            email_verified: false,
            provider: "firebase-emulator",
            uid: "owner-a".into(),
            request_id: Uuid::new_v4(),
        };
        let actor = me(&pool, &user).await.unwrap();
        assert_eq!(me(&pool, &user).await.unwrap(), actor);
        assert!(list(&pool, &user).await.unwrap().is_empty());
        let key = Uuid::new_v4();
        let first = create(&pool, &user, key, " Cedar ").await.unwrap();
        assert_eq!(
            create(&pool, &user, key, "Cedar").await.unwrap().id,
            first.id
        );
        assert!(matches!(
            create(&pool, &user, key, "Other").await,
            Err(Failure::Conflict)
        ));
        let events: Vec<(Uuid, Uuid, Uuid)> = sqlx::query_as(
            "SELECT actor_id,business_id,request_id FROM audit_events
 WHERE action='business.created'",
        )
        .fetch_all(&admin)
        .await
        .unwrap();
        assert_eq!(events, [(actor, first.id, user.request_id)]);
        let other = Identity {
            email: None,
            email_verified: false,
            provider: "firebase-emulator",
            uid: "owner-b".into(),
            request_id: Uuid::new_v4(),
        };
        let other_id = me(&pool, &other).await.unwrap();
        let mut tx = pool.begin().await.unwrap();
        tenancy::set_context(&mut tx, &other, first.id)
            .await
            .unwrap();
        assert!(!tenancy::allowed(&mut tx, &other, first.id, "catalog.edit")
            .await
            .unwrap());
        assert_eq!(
            sqlx::query_scalar::<_, i64>("SELECT count(*) FROM businesses")
                .fetch_one(&mut *tx)
                .await
                .unwrap(),
            0
        );
        let denied = sqlx::query(
            "INSERT INTO memberships(id,user_id,business_id,role,status)
 VALUES(gen_random_uuid(),$1,$2,'owner','active')",
        )
        .bind(other_id)
        .bind(first.id)
        .execute(&mut *tx)
        .await
        .unwrap_err();
        assert_eq!(
            denied.as_database_error().unwrap().code().as_deref(),
            Some("42501")
        );
        tx.rollback().await.unwrap();
        assert_eq!(
            sqlx::query_scalar::<_, i64>("SELECT count(*) FROM users")
                .fetch_one(&pool)
                .await
                .unwrap(),
            0
        );
        sqlx::query(include_str!("../../tests/transfer_fixture.sql"))
            .bind(first.id)
            .execute(&admin)
            .await
            .unwrap();
        sqlx::query("UPDATE memberships SET status='revoked' WHERE user_id=$1")
            .bind(actor)
            .execute(&admin)
            .await
            .unwrap();
        assert!(matches!(
            create(&pool, &user, key, "Cedar").await,
            Err(Failure::Conflict)
        ));
        assert!(list(&pool, &user).await.unwrap().is_empty());
        sqlx::query(
            "REVOKE INSERT (business_id,actor_id,action,request_id)
 ON audit_events FROM platform_runtime",
        )
        .execute(&admin)
        .await
        .unwrap();
        assert!(matches!(
            create(&pool, &other, key, "Rollback").await,
            Err(Failure::Database(_))
        ));
        assert!(list(&pool, &other).await.unwrap().is_empty());
        assert_eq!(
            sqlx::query_scalar::<_, i64>(
                "SELECT count(*) FROM businesses WHERE created_by IS NOT NULL"
            )
            .fetch_one(&admin)
            .await
            .unwrap(),
            1
        );
        assert_eq!(
            sqlx::query_scalar::<_, i64>("SELECT count(*) FROM memberships WHERE user_id=$1")
                .bind(other_id)
                .fetch_one(&admin)
                .await
                .unwrap(),
            0
        );
        pool.close().await;
    }
}
