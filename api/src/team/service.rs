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
    Missing,
    Denied,
    AlreadyMember,
    Primary,
    Closed,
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
    action: &'static str,
) -> Result<Transaction<'static, Postgres>, Failure> {
    let mut tx = crate::telemetry::begin(pool).await?;
    repository::lock_team(&mut tx, ctx.business).await?;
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
        "catalog_only" => "staff.invite.catalog_only",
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
    let actor = user(&mut tx).await?.ok_or(Failure::Closed)?;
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
    crate::telemetry::target(id);
    Ok(code)
}
pub async fn accept(pool: &PgPool, identity: &Identity, code: Uuid) -> Result<Uuid, Failure> {
    let email = identity
        .email
        .as_deref()
        .filter(|_| identity.email_verified)
        .ok_or(Failure::Denied)?;
    let mut tx = crate::telemetry::begin(pool).await?;
    tenancy::set_context(&mut tx, identity, Uuid::nil()).await?;
    crate::onboarding::repository::lock_identity(&mut tx).await?;
    let actor = user(&mut tx).await?.ok_or(Failure::Closed)?;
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
    crate::telemetry::tenant(business, None);
    crate::telemetry::target(id);
    Ok(business)
}

#[derive(serde::Serialize, sqlx::FromRow)]
pub struct Member {
    pub id: Uuid,
    email: String,
    pub role: String,
    pub status: String,
}
pub async fn members(pool: &PgPool, ctx: &Context) -> Result<Vec<Member>, Failure> {
    let mut tx = authorized(pool, ctx, "staff.list").await?;
    repository::directory(&mut tx, ctx.business).await?;
    let members = repository::members(&mut tx, ctx.business, None).await?;
    tx.commit().await?;
    Ok(members)
}
pub async fn change(
    pool: &PgPool,
    ctx: &Context,
    id: Uuid,
    role: Option<String>,
) -> Result<Member, Failure> {
    if !matches!(
        role.as_deref(),
        None | Some("admin" | "employee" | "catalog_only")
    ) {
        return Err(Failure::Invalid);
    }
    let mut tx = authorized(
        pool,
        ctx,
        if role.is_some() {
            "staff.change"
        } else {
            "staff.remove.employee"
        },
    )
    .await?;
    let actor = user(&mut tx).await?.ok_or(Failure::Closed)?;
    repository::directory(&mut tx, ctx.business).await?;
    let mut target = repository::members(&mut tx, ctx.business, Some(id))
        .await?
        .pop()
        .ok_or(Failure::Missing)?;
    let action = if let Some(new_role) = role {
        if new_role == target.role {
            return Ok(target);
        }
        let promotion = new_role == "admin" || target.role == "catalog_only";
        target.role = new_role;
        if promotion {
            "staff.promoted"
        } else {
            "staff.demoted"
        }
    } else {
        let capability = match target.role.as_str() {
            "admin" => "staff.remove.admin",
            "catalog_only" => "staff.remove.catalog_only",
            "employee" => "staff.remove.employee",
            _ => return Err(Failure::Denied),
        };
        if !tenancy::allowed(&mut tx, &ctx.subject, ctx.business, capability).await? {
            return Err(Failure::Denied);
        }
        target.status = "revoked".into();
        "staff.revoked"
    };
    repository::change(
        &mut tx,
        ctx.business,
        actor,
        &target,
        action,
        ctx.request_id,
    )
    .await?;
    tx.commit().await?;
    crate::telemetry::target(target.id);
    Ok(target)
}

#[derive(serde::Serialize, sqlx::FromRow)]
pub struct Candidate {
    id: Uuid,
    label: String,
    role: String,
    designation: String,
    relation: String,
}
pub async fn owners(pool: &PgPool, ctx: &Context) -> Result<Vec<Candidate>, Failure> {
    let mut tx = authorized(pool, ctx, "ownership.manage").await?;
    let rows = repository::owners(&mut tx, ctx.business).await?;
    tx.commit().await?;
    Ok(rows)
}
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Appointment {
    membership_id: Uuid,
    action: String,
}
pub async fn appoint(pool: &PgPool, ctx: &Context, input: Appointment) -> Result<(), Failure> {
    let transfer = match input.action.as_str() {
        "transfer" => true,
        "add" => false,
        _ => return Err(Failure::Invalid),
    };
    let mut tx = authorized(pool, ctx, "ownership.manage").await?;
    let actor = user(&mut tx).await?.ok_or(Failure::Closed)?;
    let rows = repository::owners(&mut tx, ctx.business).await?;
    if !rows
        .iter()
        .any(|m| m.relation == "self" && m.designation == "primary")
    {
        return Err(Failure::Denied);
    }
    let target = rows
        .iter()
        .find(|m| m.id == input.membership_id && m.relation == "other")
        .ok_or(Failure::Missing)?;
    if !transfer && target.role != "admin" {
        return Err(Failure::Invalid);
    }
    repository::appoint(
        &mut tx,
        ctx.business,
        actor,
        target.id,
        transfer,
        ctx.request_id,
    )
    .await?;
    tx.commit().await?;
    crate::telemetry::target(target.id);
    Ok(())
}
pub async fn close(pool: &PgPool, identity: &Identity) -> Result<(), Failure> {
    let mut tx = crate::telemetry::begin(pool).await?;
    tenancy::set_context(&mut tx, identity, Uuid::nil()).await?;
    crate::onboarding::repository::lock_identity(&mut tx).await?;
    let actor = user(&mut tx).await?.ok_or(Failure::Closed)?;
    for b in repository::active_stores(&mut tx, actor).await? {
        repository::lock_team(&mut tx, b).await?;
        tenancy::set_context(&mut tx, identity, b).await?;
        if let Some((id, primary)) = repository::departing(&mut tx, b, actor).await? {
            if primary {
                return Err(Failure::Primary);
            }
            repository::leave(&mut tx, b, actor, id, identity.request_id).await?;
        }
    }
    repository::close(&mut tx, actor, identity.request_id).await?;
    tx.commit().await?;
    Ok(())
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
    async fn ownership_is_atomic_and_serialized(admin: PgPool) {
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
        let ctx = Context {
            subject: owner,
            business,
            request_id: Uuid::new_v4(),
        };

        for name in ["one", "two"] {
            let code = invite(
                &pool,
                &ctx,
                Input {
                    role: "admin".into(),
                    ..employee(name)
                },
            )
            .await
            .unwrap();
            accept(&pool, &identity(name), code).await.unwrap();
        }
        let staff = members(&pool, &ctx).await.unwrap();
        let transfer = |index: usize| {
            appoint(
                &pool,
                &ctx,
                Appointment {
                    membership_id: staff[index].id,
                    action: "transfer".into(),
                },
            )
        };
        sqlx::query("REVOKE INSERT(membership_id) ON audit_events FROM platform_runtime")
            .execute(&admin)
            .await
            .unwrap();
        assert!(matches!(transfer(0).await, Err(Failure::Database(_))));
        assert_eq!(members(&pool, &ctx).await.unwrap().len(), 2);
        assert!(matches!(
            close(&pool, &ctx.subject).await,
            Err(Failure::Primary)
        ));
        sqlx::query("GRANT INSERT(membership_id) ON audit_events TO platform_runtime")
            .execute(&admin)
            .await
            .unwrap();
        let (left, right) = tokio::join!(transfer(0), transfer(1));
        assert!(matches!(
            (left, right),
            (Ok(()), Err(Failure::Denied)) | (Err(Failure::Denied), Ok(()))
        ));
        assert_eq!(members(&pool, &ctx).await.unwrap().len(), 1);
        close(&pool, &ctx.subject).await.unwrap();
        assert!(matches!(
            close(&pool, &ctx.subject).await,
            Err(Failure::Closed)
        ));
        let counts:(i64,i64)=sqlx::query_as("SELECT count(*) FILTER(WHERE action='owner.transferred'),count(*) FILTER(WHERE action='account.closed') FROM audit_events WHERE business_id=$1").bind(business).fetch_one(&admin).await.unwrap();
        assert_eq!(counts, (1, 1));
    }
    #[sqlx::test(migrations = "./migrations")]
    async fn revocation_is_atomic_and_clears_pooled_scope(admin: PgPool) {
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
            .max_connections(1)
            .connect_with(options)
            .await
            .unwrap();
        let owner = identity("creator");
        let business = create(&pool, &owner, Uuid::new_v4(), "Studio")
            .await
            .unwrap()
            .id;
        let ctx = Context {
            subject: owner,
            business,
            request_id: Uuid::new_v4(),
        };
        let staff = identity("staff");
        let invite_code = invite(&pool, &ctx, employee("staff")).await.unwrap();
        accept(&pool, &staff, invite_code).await.unwrap();
        let id = members(&pool, &ctx).await.unwrap()[0].id;
        let owner_id: Uuid = sqlx::query_scalar("SELECT id FROM memberships WHERE role='owner'")
            .fetch_one(&admin)
            .await
            .unwrap();
        assert!(matches!(
            change(&pool, &ctx, owner_id, None).await,
            Err(Failure::Missing)
        ));
        let mut tx = pool.begin().await.unwrap();
        tenancy::set_context(&mut tx, &staff, business)
            .await
            .unwrap();
        assert!(matches!(
            repository::directory(&mut tx, business).await,
            Err(sqlx::Error::RowNotFound)
        ));
        assert_eq!(
            sqlx::query("UPDATE memberships SET role='admin' WHERE id=$1")
                .bind(id)
                .execute(&mut *tx)
                .await
                .unwrap()
                .rows_affected(),
            0
        );
        tx.rollback().await.unwrap();

        sqlx::query("REVOKE INSERT(membership_id) ON audit_events FROM platform_runtime")
            .execute(&admin)
            .await
            .unwrap();
        assert!(matches!(
            change(&pool, &ctx, id, None).await,
            Err(Failure::Database(_))
        ));
        assert_eq!(members(&pool, &ctx).await.unwrap().len(), 1);
        sqlx::query("GRANT INSERT(membership_id) ON audit_events TO platform_runtime")
            .execute(&admin)
            .await
            .unwrap();
        assert_eq!(
            change(&pool, &ctx, id, None).await.unwrap().status,
            "revoked"
        );
        assert!(members(&pool, &ctx).await.unwrap().is_empty());
        let event:(Uuid,Uuid,Uuid)=sqlx::query_as(
          "SELECT business_id,membership_id,request_id FROM audit_events WHERE action='staff.revoked'")
          .fetch_one(&admin).await.unwrap();
        assert_eq!(event, (business, id, ctx.request_id));
        let mut tx = pool.begin().await.unwrap();
        tenancy::set_context(&mut tx, &staff, business)
            .await
            .unwrap();
        assert!(!tenancy::allowed(&mut tx, &staff, business, "catalog.edit")
            .await
            .unwrap());
        assert_eq!(
            sqlx::query_scalar::<_, i64>("SELECT count(*) FROM businesses")
                .fetch_one(&mut *tx)
                .await
                .unwrap(),
            0
        );
        assert!(sqlx::query_scalar::<_, bool>(
            "SELECT nullif(current_setting('app.staff_directory',true),'') IS NULL"
        )
        .fetch_one(&mut *tx)
        .await
        .unwrap());
        tx.rollback().await.unwrap();
        pool.close().await;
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
    #[sqlx::test(migrations = "./migrations")]
    async fn catalog_only_membership(admin: PgPool) {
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
            .max_connections(1)
            .connect_with(options)
            .await
            .unwrap();
        let owner = identity("creator");
        let business = create(&pool, &owner, Uuid::new_v4(), "Studio")
            .await
            .unwrap()
            .id;
        let other = create(&pool, &owner, Uuid::new_v4(), "Other")
            .await
            .unwrap()
            .id;
        let owner_ctx = || Context {
            subject: identity("creator"),
            business,
            request_id: Uuid::new_v4(),
        };
        let staff = identity("editor");
        let invitation = || Input {
            role: "catalog_only".into(),
            ..employee("editor")
        };
        let code = invite(&pool, &owner_ctx(), invitation()).await.unwrap();
        accept(&pool, &staff, code).await.unwrap();
        let id = members(&pool, &owner_ctx()).await.unwrap()[0].id;
        let manager = Context {
            subject: identity("manager"),
            business,
            request_id: Uuid::new_v4(),
        };
        let code = invite(
            &pool,
            &owner_ctx(),
            Input {
                role: "admin".into(),
                ..employee("manager")
            },
        )
        .await
        .unwrap();
        accept(&pool, &manager.subject, code).await.unwrap();
        assert!(matches!(
            invite(&pool, &manager, invitation()).await,
            Err(Failure::Denied)
        ));
        assert!(matches!(
            change(&pool, &manager, id, None).await,
            Err(Failure::Denied)
        ));
        for role in ["employee", "catalog_only"] {
            let saved = change(&pool, &owner_ctx(), id, Some(role.into()))
                .await
                .unwrap();
            assert_eq!(saved.role, role);
            let mut tx = pool.begin().await.unwrap();
            tenancy::set_context(&mut tx, &staff, business)
                .await
                .unwrap();
            assert_eq!(
                tenancy::allowed(&mut tx, &staff, business, "orders.fulfill")
                    .await
                    .unwrap(),
                role == "employee"
            );
            assert_eq!(
                sqlx::query_scalar::<_, bool>("SELECT fulfillment_member($1)")
                    .bind(business)
                    .fetch_one(&mut *tx)
                    .await
                    .unwrap(),
                role == "employee"
            );
            tx.rollback().await.unwrap();
        }
        sqlx::query("INSERT INTO products(id,business_id,name,slug,unit_price_minor,currency)
            SELECT gen_random_uuid(),id,'Sample','sample',1295,'USD' FROM businesses WHERE id IN ($1,$2)")
            .bind(business).bind(other).execute(&admin).await.unwrap();
        let mut tx = pool.begin().await.unwrap();
        tenancy::set_context(&mut tx, &staff, business)
            .await
            .unwrap();
        let visible: Vec<Uuid> =
            sqlx::query_scalar("UPDATE products SET name='Edited' RETURNING business_id")
                .fetch_all(&mut *tx)
                .await
                .unwrap();
        assert_eq!(visible, vec![business]);
        let err = sqlx::query("UPDATE products SET unit_price_minor=1")
            .execute(&mut *tx)
            .await
            .unwrap_err();
        assert_eq!(
            err.as_database_error().unwrap().code().as_deref(),
            Some("42501")
        );
        tx.rollback().await.unwrap();
        assert_eq!(
            sqlx::query_scalar::<_, i64>("SELECT count(*) FROM products")
                .fetch_one(&pool)
                .await
                .unwrap(),
            0
        );
        change(&pool, &owner_ctx(), id, None).await.unwrap();
        for scope in [business, other] {
            let mut tx = pool.begin().await.unwrap();
            tenancy::set_context(&mut tx, &staff, scope).await.unwrap();
            assert_eq!(
                sqlx::query_scalar::<_, i64>("SELECT count(*) FROM products")
                    .fetch_one(&mut *tx)
                    .await
                    .unwrap(),
                0
            );
            tx.rollback().await.unwrap();
        }
    }
}
