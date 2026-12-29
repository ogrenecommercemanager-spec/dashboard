use super::{
    repository::{self, Record},
    LocalProvider,
};
use crate::tenancy::{self, Context};
use sqlx::{PgPool, Postgres, Transaction};
use std::time::Duration;
use uuid::uuid;

pub(super) enum Failure {
    Forbidden,
    Unavailable,
    Database,
    Conflict,
}
impl From<sqlx::Error> for Failure {
    fn from(_: sqlx::Error) -> Self {
        Self::Database
    }
}
async fn authorized(
    pool: &PgPool,
    ctx: &Context,
    capability: &'static str,
) -> Result<Transaction<'static, Postgres>, Failure> {
    let mut tx = pool.begin().await?;
    tenancy::set_context(&mut tx, &ctx.subject, ctx.business).await?;
    if !tenancy::allowed(&mut tx, &ctx.subject, ctx.business, capability).await? {
        return Err(Failure::Forbidden);
    }
    Ok(tx)
}
pub(super) async fn run(
    pool: &PgPool,
    ctx: &Context,
    adapter: Option<LocalProvider>,
) -> Result<Record, Failure> {
    let mut tx = authorized(pool, ctx, "storefront.provision").await?;
    let provider = adapter.ok_or(Failure::Unavailable)?;
    let dynamic;
    let alias = if ctx.business == uuid!("10000000-0000-4000-8000-000000000001") {
        "cedar"
    } else if ctx.business == uuid!("10000000-0000-4000-8000-000000000002") {
        "birch"
    } else {
        if !ctx.subject.email_verified {
            return Err(Failure::Forbidden);
        }
        dynamic = repository::onboarding_alias(&mut tx, ctx.business)
            .await?
            .ok_or(Failure::Unavailable)?;
        dynamic.as_str()
    };
    let guided = alias.starts_with("shop-");
    let domain = format!("{alias}.localhost:{}", provider.preview_port);
    let (record, claimed) =
        repository::reserve(&mut tx, ctx.business, "06.3", &domain, ctx.request_id).await?;
    if record.preview_domain != domain || record.starter_version != "06.3" {
        return Err(Failure::Unavailable);
    }
    if claimed && guided {
        repository::dispatch(&mut tx, &record, ctx.request_id).await?;
    }
    tx.commit().await?;
    if !claimed {
        return Ok(with_access(record, &provider));
    }
    let client = reqwest::Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(45))
        .build()
        .map_err(|_| Failure::Unavailable)?;
    let outcome = client
        .post(format!("http://127.0.0.1:{}/build", provider.adapter_port))
        .bearer_auth(provider.capability)
        .json(&record)
        .send()
        .await;
    let status = if matches!(outcome,Ok(res) if res.status()==reqwest::StatusCode::CREATED) {
        "ready"
    } else {
        "failed"
    };
    let mut tx = authorized(pool, ctx, "storefront.provision").await?;
    let result = repository::finish(&mut tx, ctx.business, ctx.request_id, status).await?;
    if guided {
        repository::outcome(&mut tx, &result, ctx.request_id).await?;
    }
    tx.commit().await?;
    tracing::info!(request_id=%ctx.request_id,repo_id=%record.repo_id,status,"local preview");
    Ok(with_access(result, &provider))
}

fn with_access(mut r: Record, provider: &LocalProvider) -> Record {
    use hmac::{Hmac, Mac};
    if r.status == "ready" && r.preview_domain.starts_with("shop-") {
        let expires = jsonwebtoken::get_current_timestamp() + 60;
        let mut mac =
            Hmac::<sha2::Sha256>::new_from_slice(provider.capability.to_string().as_bytes())
                .expect("HMAC key");
        mac.update(format!("{}:{expires}", r.repo_id).as_bytes());
        let sig = mac.finalize().into_bytes();
        r.access = Some(format!(
            "https://{}/?expires={expires}&sig={sig:x}",
            r.preview_domain
        ));
    }
    r
}

#[derive(serde::Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct RecoveryRequest {
    current_id: uuid::Uuid,
    restore_id: uuid::Uuid,
}

#[derive(serde::Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct RecoveryView {
    business_id: uuid::Uuid,
    current_id: String,
    restore_id: String,
    starter_version: String,
    status: String,
    digest: String,
}

pub(super) async fn recovery(
    pool: &PgPool,
    ctx: &Context,
    adapter: Option<LocalProvider>,
    request: Option<RecoveryRequest>,
) -> Result<RecoveryView, Failure> {
    let mut tx = authorized(pool, ctx, "storefront.restore").await?;
    let provider = adapter.ok_or(Failure::Unavailable)?;
    let repo = repository::ready_repo(&mut tx, ctx.business)
        .await?
        .ok_or(Failure::Conflict)?;
    tx.commit().await?;
    let result = reqwest::Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(30))
        .build()
        .map_err(|_| Failure::Unavailable)?
        .post(format!(
            "http://127.0.0.1:{}/recovery",
            provider.adapter_port
        ))
        .bearer_auth(provider.capability)
        .json(
            &serde_json::json!({"business":ctx.business,"repo":repo,"actor":ctx.subject.uid,
            "request_id":ctx.request_id,"request":request}),
        )
        .send()
        .await
        .map_err(|_| Failure::Unavailable)?;
    match result.status().as_u16() {
        200 => {
            let view: RecoveryView = result.json().await.map_err(|_| Failure::Unavailable)?;
            if view.business_id != ctx.business {
                return Err(Failure::Conflict);
            }
            Ok(view)
        }
        403 => Err(Failure::Forbidden),
        409 => Err(Failure::Conflict),
        _ => Err(Failure::Unavailable),
    }
}
