mod repository;
mod service;
use crate::{
    error::{error, ApiResult},
    state::AppState,
    tenancy::Context,
};
use axum::{
    extract::State,
    http::{header, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use serde_json::Value;

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Command {
    revision: i32,
    action: String,
    plan: String,
}

fn response(value: Value) -> Response {
    ([(header::CACHE_CONTROL, "no-store")], Json(value)).into_response()
}
pub async fn read(State(s): State<AppState>, c: Context) -> ApiResult<Response> {
    service::review(&s.pool, c, None).await.map(response)
}
pub async fn write(
    State(s): State<AppState>,
    c: Context,
    body: Result<Json<Value>, axum::extract::rejection::JsonRejection>,
) -> ApiResult<Response> {
    let cmd = body
        .ok()
        .and_then(|Json(v)| serde_json::from_value(v).ok())
        .ok_or_else(|| {
            error(
                StatusCode::BAD_REQUEST,
                "INVALID_INPUT",
                "Invalid pricing command.",
            )
        })?;
    service::review(&s.pool, c, Some(cmd)).await.map(response)
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Extension {
    revision: i32,
    days: i32,
}

pub async fn extend(
    State(s): State<AppState>,
    c: Context,
    body: Result<Json<Extension>, axum::extract::rejection::JsonRejection>,
) -> ApiResult<Response> {
    let Json(input) = body.map_err(|_| {
        error(
            StatusCode::BAD_REQUEST,
            "INVALID_INPUT",
            "Expected a trial revision and whole days.",
        )
    })?;
    service::extend(&s.pool, c, input).await.map(response)
}

mod billing;
pub async fn billing_status(State(s): State<AppState>, c: Context) -> ApiResult<Response> {
    billing::run(&s.pool, c, false).await.map(response)
}
pub async fn billing_setup(State(s): State<AppState>, c: Context) -> ApiResult<Response> {
    billing::run(&s.pool, c, true).await.map(response)
}

mod monthly;
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Consent {
    revision: i32,
    trial_revision: i32,
}
pub async fn history(State(s): State<AppState>, c: Context) -> ApiResult<Response> {
    monthly::review(&s.pool, c, None).await.map(response)
}
pub async fn schedule(
    State(s): State<AppState>,
    c: Context,
    body: Result<Json<Consent>, axum::extract::rejection::JsonRejection>,
) -> ApiResult<Response> {
    let Json(consent) = body.map_err(|_| {
        error(
            StatusCode::BAD_REQUEST,
            "INVALID_INPUT",
            "Expected current agreement and trial revisions.",
        )
    })?;
    monthly::review(&s.pool, c, Some(consent))
        .await
        .map(response)
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Period {
    year: i32,
    month: i32,
}
pub async fn statement(
    State(s): State<AppState>,
    c: Context,
    body: Result<Json<Period>, axum::extract::rejection::JsonRejection>,
) -> ApiResult<Response> {
    let Json(period) = body.map_err(|_| {
        error(
            StatusCode::BAD_REQUEST,
            "INVALID_INPUT",
            "Expected year and month.",
        )
    })?;
    service::statement(&s.pool, c, period).await.map(response)
}

mod transfers;
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Transfer {
    request_id: uuid::Uuid,
    cents: i32,
    reason: String,
}
pub async fn transfer(
    State(s): State<AppState>,
    c: Context,
    body: Result<Json<Transfer>, axum::extract::rejection::JsonRejection>,
) -> ApiResult<Response> {
    let Json(input) = body.map_err(|_| {
        error(
            StatusCode::BAD_REQUEST,
            "INVALID_INPUT",
            "Expected a transfer request.",
        )
    })?;
    transfers::send(&s.pool, c, input).await.map(response)
}
