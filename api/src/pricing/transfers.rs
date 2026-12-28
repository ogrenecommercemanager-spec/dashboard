use super::{repository as repo, Transfer};
use crate::{
    connect::provider::sandbox,
    error::{error, ApiResult},
    tenancy::Context,
};
use axum::http::StatusCode;
use serde_json::{json, Value};
use sqlx::PgPool;

pub(super) async fn send(pool: &PgPool, c: Context, mut input: Transfer) -> ApiResult<Value> {
    let conflict = || {
        error(
            StatusCode::CONFLICT,
            "CONFLICT",
            "Check destination readiness and pending transfers.",
        )
    };
    let unavailable = || {
        error(
            StatusCode::SERVICE_UNAVAILABLE,
            "UNAVAILABLE",
            "Transfer unconfirmed. Reconcile before starting another.",
        )
    };
    let db = |_: sqlx::Error| unavailable();
    input.reason = input.reason.trim().to_owned();
    if !(1..=99_999_999).contains(&input.cents)
        || !(1..=240).contains(&input.reason.chars().count())
        || input.request_id.is_nil()
    {
        return Err(error(
            StatusCode::BAD_REQUEST,
            "INVALID_INPUT",
            "Enter a positive USD amount and a reason.",
        ));
    }
    let key = input.request_id;
    loop {
        let mut tx = repo::begin(pool, &c).await.map_err(db)?;
        if !repo::can_transfer(&mut tx, c.business).await.map_err(db)? {
            return Err(error(
                StatusCode::FORBIDDEN,
                "FORBIDDEN",
                "Transfer permission required.",
            ));
        }
        let found = repo::payment_request(&mut tx, c.business, key)
            .await
            .map_err(db)?;
        if let Some(ref p) = found {
            if p.request_id != key || p.cents != input.cents || p.reason != input.reason {
                return Err(conflict());
            }
            if let Some(id) = &p.provider_id {
                return Ok(json!({"reference":id,"cents":p.cents}));
            }
        }
        crate::controls::allow(crate::controls::Action::Transfer).await?;
        let account = repo::destination(&mut tx, c.business)
            .await
            .map_err(db)?
            .ok_or_else(conflict)?;
        let Some(p) = found else {
            repo::reserve_transfer(&mut tx, c.business, &input, &account)
                .await
                .map_err(db)?;
            tx.commit().await.map_err(db)?;
            continue;
        };
        if !p.retryable || p.destination != account {
            return Err(conflict());
        }
        // Verify the CLI environment before issuing the platform debit.
        sandbox(&[], &["get", "/v1/balance"])
            .await
            .filter(|v| v["object"] == "balance")
            .ok_or_else(unavailable)?;
        let v = sandbox(
            &[],
            &[
                "post",
                "/v1/transfers",
                "-i",
                &format!("oem-merchant-{key}"),
                "-d",
                "currency=usd",
                "-d",
                &format!("amount={}", input.cents),
                "-d",
                &format!("destination={account}"),
                "-d",
                &format!("metadata[oem_request]={key}"),
            ],
        )
        .await
        .ok_or_else(unavailable)?;
        let reference = v["id"]
            .as_str()
            .filter(|s| s.starts_with("tr_"))
            .ok_or_else(unavailable)?;
        if v["object"] != "transfer"
            || v["currency"] != "usd"
            || v["amount"] != input.cents
            || v["destination"] != account
            || v["reversed"] != false
            || v["amount_reversed"] != 0
            || v["metadata"]["oem_request"] != key.to_string()
        {
            return Err(unavailable());
        }
        if !repo::confirm_transfer(&mut tx, key, reference)
            .await
            .map_err(db)?
        {
            return Err(unavailable());
        }
        tx.commit().await.map_err(db)?;
        return Ok(json!({"reference":reference,"cents":input.cents}));
    }
}
