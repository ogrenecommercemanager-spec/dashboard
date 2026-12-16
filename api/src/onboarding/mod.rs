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
