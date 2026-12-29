pub(crate) mod repository;
pub(crate) mod service;
use crate::{error::rejection, state::AppState, tenancy::Identity};
use axum::{
    extract::{rejection::JsonRejection, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use service::Failure;

fn failure(identity: &Identity, e: Failure) -> Response {
    match e {
        Failure::Denied => rejection(StatusCode::FORBIDDEN, "FORBIDDEN"),
        Failure::Limited => rejection(StatusCode::TOO_MANY_REQUESTS, "RATE_LIMITED"),
        Failure::Missing => rejection(StatusCode::NOT_FOUND, "NOT_FOUND"),
        Failure::Closed => rejection(StatusCode::FORBIDDEN, "ACCOUNT_CLOSED"),
        Failure::Invalid => rejection(StatusCode::BAD_REQUEST, "INVALID_INPUT"),
        Failure::Conflict => rejection(StatusCode::CONFLICT, "IDEMPOTENCY_CONFLICT"),
        Failure::Database(sqlstate) => {
            tracing::error!(request_id=%identity.request_id,?sqlstate,"owner transaction failed");
            rejection(StatusCode::INTERNAL_SERVER_ERROR, "DB_ERROR")
        }
    }
}
pub async fn me(State(state): State<AppState>, user: Identity) -> Response {
    match service::me(&state.pool, &user).await {
        Ok(id) => Json(serde_json::json!({"id":id})).into_response(),
        Err(e) => failure(&user, e),
    }
}
pub async fn list(State(state): State<AppState>, user: Identity) -> Response {
    match service::list(&state.pool, &user).await {
        Ok(rows) => Json(rows).into_response(),
        Err(e) => failure(&user, e),
    }
}
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Input {
    name: String,
}
pub async fn create(
    State(state): State<AppState>,
    user: Identity,
    headers: HeaderMap,
    body: Result<Json<Input>, JsonRejection>,
) -> Response {
    let mut keys = headers.get_all("idempotency-key").iter();
    let key = keys.next().and_then(|v| v.to_str().ok()?.parse().ok());
    let (Some(key), None, Ok(Json(input))) = (key, keys.next(), body) else {
        return failure(&user, Failure::Invalid);
    };
    match service::create(&state.pool, &user, key, &input.name).await {
        Ok(b) => (StatusCode::CREATED, Json(b)).into_response(),
        Err(e) => failure(&user, e),
    }
}

use crate::tenancy::Context;
use axum::extract::Path;
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Start {
    name: String,
    country: String,
    challenge_id: uuid::Uuid,
}
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Profile {
    version: i32,
    timezone: String,
    reference: String,
}

pub async fn challenge(State(state): State<AppState>, user: Identity) -> Response {
    match service::challenge(&state.pool, &user).await {
        Ok(id) => Json(serde_json::json!({"id":id})).into_response(),
        Err(e) => failure(&user, e),
    }
}
pub async fn start(
    State(state): State<AppState>,
    user: Identity,
    headers: HeaderMap,
    body: Result<Json<Start>, JsonRejection>,
) -> Response {
    let mut keys = headers.get_all("idempotency-key").iter();
    let key = keys.next().and_then(|v| v.to_str().ok()?.parse().ok());
    let (Some(key), None, Ok(Json(input))) = (key, keys.next(), body) else {
        return failure(&user, Failure::Invalid);
    };
    match service::start(&state.pool, &user, key, input).await {
        Ok(b) => (StatusCode::CREATED, Json(b)).into_response(),
        Err(e) => failure(&user, e),
    }
}
pub async fn state(State(state): State<AppState>, ctx: Context) -> Response {
    match service::progress(&state.pool, &ctx, None).await {
        Ok(s) => Json(s).into_response(),
        Err(e) => failure(&ctx.subject, e),
    }
}
pub async fn complete(
    State(state): State<AppState>,
    ctx: Context,
    Path(step): Path<String>,
    body: Result<Json<Profile>, JsonRejection>,
) -> Response {
    let Ok(Json(input)) = body else {
        return failure(&ctx.subject, Failure::Invalid);
    };
    match service::progress(&state.pool, &ctx, Some((step, input))).await {
        Ok(s) => Json(s).into_response(),
        Err(e) => failure(&ctx.subject, e),
    }
}

#[cfg(test)]
mod tests;

mod drafts;
pub async fn latest(State(state): State<AppState>, ctx: Context) -> Response {
    match drafts::apply(&state.pool, &ctx, None).await {
        Ok(d) => Json(d).into_response(),
        Err(e) => failure(&ctx.subject, e),
    }
}
pub async fn draft(
    State(state): State<AppState>,
    ctx: Context,
    body: Result<Json<drafts::Command>, JsonRejection>,
) -> Response {
    let Ok(Json(command)) = body else {
        return failure(&ctx.subject, Failure::Invalid);
    };
    match drafts::apply(&state.pool, &ctx, Some(command)).await {
        Ok(d) => Json(d).into_response(),
        Err(e) => failure(&ctx.subject, e),
    }
}

mod launch;
pub async fn launch(
    State(state): State<AppState>,
    ctx: Context,
    adapter: Option<axum::Extension<crate::storefronts::LocalProvider>>,
    body: Result<Json<launch::Settings>, JsonRejection>,
) -> Response {
    let Ok(Json(input)) = body else {
        return failure(&ctx.subject, Failure::Invalid);
    };
    match launch::check(&state.pool, &ctx, adapter.map(|ext| ext.0), input).await {
        Ok(view) => Json(view).into_response(),
        Err(e) => failure(&ctx.subject, e),
    }
}
