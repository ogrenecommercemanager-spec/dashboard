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
async fn begin(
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
        repository::audit(&mut tx, actor, b.id, identity.request_id).await?;
        b
    } else {
        repository::replay(&mut tx, actor, key)
            .await?
            .filter(|old| old.name == name)
            .ok_or(Failure::Conflict)?
    };
    tx.commit().await?;
    crate::telemetry::tenant(result.id, Some(result.name.clone()));
    Ok(result)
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
