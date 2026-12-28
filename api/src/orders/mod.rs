pub(crate) mod repository;
mod service;

use crate::{state::AppState, tenancy::Context};
use axum::{
    extract::{rejection::JsonRejection, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use service::{Draft, Failure};

pub async fn create(
    State(state): State<AppState>,
    ctx: Context,
    headers: HeaderMap,
    input: Result<Json<Draft>, JsonRejection>,
) -> Response {
    let mut keys = headers.get_all("idempotency-key").iter();
    let key = keys.next().and_then(|v| v.to_str().ok()?.parse().ok());
    let result = match (key, keys.next(), input) {
        (Some(key), None, Ok(Json(draft))) => service::create(&state.pool, &ctx, key, draft).await,
        _ => Err(Failure::Invalid),
    };
    let request_id = ctx.request_id;
    match result {
        Ok(order) => (StatusCode::CREATED, Json(order)).into_response(),
        Err(error) => {
            let (status, code) = match error {
                Failure::Invalid => (StatusCode::BAD_REQUEST, "INVALID_INPUT"),
                Failure::Forbidden => (StatusCode::FORBIDDEN, "FORBIDDEN"),
                Failure::Unavailable => (StatusCode::NOT_FOUND, "PRODUCT_UNAVAILABLE"),
                Failure::Conflict => (StatusCode::CONFLICT, "IDEMPOTENCY_CONFLICT"),
                Failure::Database => {
                    tracing::error!(%request_id,"draft order transaction failed");
                    (StatusCode::INTERNAL_SERVER_ERROR, "DB_ERROR")
                }
            };
            crate::error::rejection(status, code)
        }
    }
}
