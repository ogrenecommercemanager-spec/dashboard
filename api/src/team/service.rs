use super::repository;
use crate::{
    onboarding::repository::user,
    tenancy::{self, Context, Identity},
};
use sqlx::{PgPool, Postgres, Transaction};
use uuid::Uuid;
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Input {
    email: String,
    role: String,
}
#[derive(serde::Serialize, sqlx::FromRow)]
pub struct Invitation {
    id: Uuid,
    email: String,
    role: String,
    status: String,
}
#[derive(Debug)]
pub enum Failure {
    Invalid,
    SelfInvite,
    Denied,
    AlreadyMember,
    Database(Option<String>),
}
impl From<sqlx::Error> for Failure {
    fn from(e: sqlx::Error) -> Self {
        if e.as_database_error().and_then(|d| d.constraint())
            == Some("memberships_user_id_business_id_key")
        {
            return Self::AlreadyMember;
        }
        Self::Database(
            e.as_database_error()
                .and_then(|d| d.code())
                .map(|c| c.into_owned()),
        )
    }
}
async fn authorized(
    pool: &PgPool,
    ctx: &Context,
    action: &str,
) -> Result<Transaction<'static, Postgres>, Failure> {
    let mut tx = pool.begin().await?;
    tenancy::set_context(&mut tx, &ctx.subject, ctx.business).await?;
    if !tenancy::allowed(&mut tx, &ctx.subject, ctx.business, action).await? {
        return Err(Failure::Denied);
    }
    Ok(tx)
}
pub async fn list(pool: &PgPool, ctx: &Context) -> Result<Vec<Invitation>, Failure> {
    let mut tx = authorized(pool, ctx, "staff.invite.employee").await?;
    let result = repository::list(&mut tx, ctx.business).await?;
    tx.commit().await?;
    Ok(result)
}
pub async fn invite(pool: &PgPool, ctx: &Context, input: Input) -> Result<Uuid, Failure> {
    let action = match input.role.as_str() {
        "employee" => "staff.invite.employee",
        "admin" => "staff.invite.admin",
        _ => return Err(Failure::Invalid),
    };
    let mut tx = authorized(pool, ctx, action).await?;
    let email = input.email.trim().to_ascii_lowercase();
    let sender = ctx.subject.email.as_deref().ok_or(Failure::Denied)?;
    if email == sender {
        return Err(Failure::SelfInvite);
    }
    let Some((local, domain)) = email.split_once('@') else {
        return Err(Failure::Invalid);
    };
    if local.is_empty()
        || !domain.contains('.')
        || domain.contains('@')
        || domain.split('.').any(str::is_empty)
        || email.len() > 254
        || !email.bytes().all(|b| b.is_ascii_graphic())
    {
        return Err(Failure::Invalid);
    }
    let actor = user(&mut tx).await?;
    let code = Uuid::new_v4();
    let id = repository::issue(&mut tx, ctx.business, actor, &email, &input.role, code).await?;
    repository::audit(
        &mut tx,
        actor,
        ctx.business,
        id,
        "invitation.created",
        ctx.request_id,
    )
    .await?;
    tx.commit().await?;
    Ok(code)
}
pub async fn accept(pool: &PgPool, identity: &Identity, code: Uuid) -> Result<Uuid, Failure> {
    let email = identity
        .email
        .as_deref()
        .filter(|_| identity.email_verified)
        .ok_or(Failure::Denied)?;
    let mut tx = pool.begin().await?;
    tenancy::set_context(&mut tx, identity, Uuid::nil()).await?;
    let actor = user(&mut tx).await?;
    let (id, business) = repository::consume(&mut tx, actor, email, code)
        .await?
        .ok_or(Failure::Denied)?;
    tenancy::set_context(&mut tx, identity, business).await?;
    repository::audit(
        &mut tx,
        actor,
        business,
        id,
        "invitation.accepted",
        identity.request_id,
    )
    .await?;
    tx.commit().await?;
    Ok(business)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::onboarding::service::create;
    fn identity(name: &str) -> Identity {
        Identity {
            uid: name.to_owned(),
            email_verified: true,
            email: Some(format!("{name}@example.invalid")),
            provider: "firebase-emulator",
            request_id: Uuid::new_v4(),
        }
    }
    fn employee(name: &str) -> Input {
        Input {
            email: format!("{name}@example.invalid"),
            role: "employee".into(),
        }
    }
    #[sqlx::test(migrations = "./migrations")]
    async fn invite_lifecycle(admin: PgPool) {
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
        let owner = identity("owner");
        let business = create(&pool, &owner, Uuid::new_v4(), "Studio")
            .await
            .unwrap()
            .id;
        let ctx = Context {
            subject: owner,
            business,
            request_id: Uuid::new_v4(),
        };
        assert!(matches!(
            invite(
                &pool,
                &ctx,
                Input {
                    email: " OWNER@EXAMPLE.INVALID ".into(),
                    role: "employee".into()
                }
            )
            .await,
            Err(Failure::SelfInvite)
        ));
        assert!(list(&pool, &ctx).await.unwrap().is_empty());
        let expired = invite(&pool, &ctx, employee("late")).await.unwrap();
        sqlx::query("UPDATE invitations SET expires_at=now()-interval '1 second'")
            .execute(&admin)
            .await
            .unwrap();
        assert!(matches!(
            accept(&pool, &identity("late"), expired).await,
            Err(Failure::Denied)
        ));
        assert_eq!(list(&pool, &ctx).await.unwrap()[0].status, "expired");
        let code = invite(&pool, &ctx, employee("staff")).await.unwrap();
        let staff = identity("staff");
        let other = identity("staff");
        let (a, b) = tokio::join!(accept(&pool, &staff, code), accept(&pool, &other, code));
        assert!(matches!(
            (a, b),
            (Ok(_), Err(Failure::Denied)) | (Err(Failure::Denied), Ok(_))
        ));
        let counts: (i64, i64, i64) = sqlx::query_as(
            "SELECT (SELECT count(*) FROM memberships WHERE role='employee'),
           (SELECT count(*) FROM invitations WHERE accepted_at IS NOT NULL),
           (SELECT count(*) FROM audit_events WHERE action='invitation.accepted')",
        )
        .fetch_one(&admin)
        .await
        .unwrap();
        assert_eq!(counts, (1, 1, 1));

        sqlx::query(
            "INSERT INTO products(id,business_id,name,slug,unit_price_minor,currency)
              VALUES(gen_random_uuid(),$1,'Product','product',1200,'USD')",
        )
        .bind(business)
        .execute(&admin)
        .await
        .unwrap();
        let mut tx = pool.begin().await.unwrap();
        tenancy::set_context(&mut tx, &staff, business)
            .await
            .unwrap();
        let visible: i64 = sqlx::query_scalar("SELECT count(*) FROM invitations")
            .fetch_one(&mut *tx)
            .await
            .unwrap();
        assert_eq!(visible, 0);
        assert_eq!(
            sqlx::query("UPDATE products SET name='Changed'")
                .execute(&mut *tx)
                .await
                .unwrap()
                .rows_affected(),
            1
        );
        let denied = sqlx::query("UPDATE products SET unit_price_minor=1")
            .execute(&mut *tx)
            .await
            .unwrap_err();
        assert_eq!(
            denied.as_database_error().unwrap().code().as_deref(),
            Some("42501")
        );
        tx.rollback().await.unwrap();

        let retry = invite(&pool, &ctx, employee("retry")).await.unwrap();
        sqlx::query("REVOKE INSERT(invitation_id) ON audit_events FROM platform_runtime")
            .execute(&admin)
            .await
            .unwrap();
        assert!(matches!(
            accept(&pool, &identity("retry"), retry).await,
            Err(Failure::Database(_))
        ));
        assert_eq!(
            sqlx::query_scalar::<_, i64>("SELECT count(*) FROM memberships")
                .fetch_one(&admin)
                .await
                .unwrap(),
            2
        );
        assert_eq!(
            sqlx::query_scalar::<_, i64>(
                "SELECT count(*) FROM invitations WHERE accepted_at IS NOT NULL"
            )
            .fetch_one(&admin)
            .await
            .unwrap(),
            1
        );
        sqlx::query("GRANT INSERT(invitation_id) ON audit_events TO platform_runtime")
            .execute(&admin)
            .await
            .unwrap();
        assert_eq!(
            accept(&pool, &identity("retry"), retry).await.unwrap(),
            business
        );
        pool.close().await;
    }
}
