pub mod reconcile;
mod replay;
pub(crate) use repository::lock_payment;
mod repository;
mod service;
use crate::{
    connect::verified,
    error::{error, ApiResult},
    state::AppState,
    tenancy::Context,
};
use axum::{
    body::Bytes,
    extract::{rejection::JsonRejection, State},
    http::{header, HeaderMap, StatusCode},
    Json,
};
use serde_json::{json, Value};
use std::time::{SystemTime, UNIX_EPOCH};
use uuid::Uuid;

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Input {
    order_id: Uuid,
    paid_only: Option<bool>,
    shipped: Option<bool>,
    sellable_total: Option<i32>,
}

pub async fn start(
    State(s): State<AppState>,
    c: Context,
    body: Result<Json<Input>, JsonRejection>,
) -> ApiResult<impl axum::response::IntoResponse> {
    let Json(input) = body.map_err(|_| {
        error(
            StatusCode::BAD_REQUEST,
            "INVALID_INPUT",
            "Expected an order ID.",
        )
    })?;
    let result = service::start(&s.pool, &c, input).await?;
    Ok(([(header::CACHE_CONTROL, "no-store")], Json(result)))
}

pub async fn webhook(
    State(s): State<AppState>,
    headers: HeaderMap,
    raw: Bytes,
) -> ApiResult<Json<Value>> {
    let event = signed(headers, raw, "OEM_CHECKOUT_WEBHOOK_SECRET")?;
    replay::purchase(&s.pool, &event).await?;
    Ok(Json(json!({"received":true})))
}
pub async fn invoice_webhook(
    State(s): State<AppState>,
    headers: HeaderMap,
    raw: Bytes,
) -> ApiResult<Json<Value>> {
    let event = signed(headers, raw, "OEM_BILLING_WEBHOOK_SECRET")?;
    replay::invoice(&s.pool, &event).await?;
    Ok(Json(json!({"received":true})))
}
fn signed(headers: HeaderMap, raw: Bytes, variable: &str) -> ApiResult<Value> {
    let invalid = || {
        error(
            StatusCode::UNAUTHORIZED,
            "UNAUTHORIZED",
            "Unverified Checkout event.",
        )
    };
    let mut signatures = headers.get_all("stripe-signature").iter();
    let sig = signatures
        .next()
        .and_then(|h| h.to_str().ok())
        .filter(|_| signatures.next().is_none())
        .ok_or_else(invalid)?;
    let secret = std::env::var(variable).map_err(|_| invalid())?;
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| invalid())?
        .as_secs();
    verified(&raw, sig, secret.as_bytes(), now).ok_or_else(invalid)
}

mod exceptions;
mod refund;
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Refund {
    order_id: Uuid,
    prior: i32,
    #[serde(default)]
    units: i32,
    expect_credit: Option<bool>,
    amount: i32,
}
pub async fn refund_order(
    State(s): State<AppState>,
    c: Context,
    body: Result<Json<Refund>, JsonRejection>,
) -> ApiResult<impl axum::response::IntoResponse> {
    let Json(input) = body.map_err(|_| {
        error(
            StatusCode::BAD_REQUEST,
            "INVALID_INPUT",
            "Expected refund amount and prior refunded cents.",
        )
    })?;
    let result = refund::issue(&s.pool, &c, input).await?;
    Ok(([(header::CACHE_CONTROL, "no-store")], Json(result)))
}
