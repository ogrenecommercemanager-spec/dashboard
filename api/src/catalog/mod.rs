mod repository;
mod service;

use crate::state::AppState;
use axum::{
    extract::State,
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use serde_json::json;
use uuid::Uuid;

pub async fn list(State(state): State<AppState>, headers: HeaderMap) -> Response {
    let request_id = Uuid::new_v4();
    let failure = |status: StatusCode, code: &str| {
        (status,Json(json!({
 "code":code,"message":status.canonical_reason().unwrap_or("Request failed"),"request_id":request_id
 }))).into_response()
    };
    // Only registered in local mode. These synthetic credentials never prove Firebase identity.
    let subject = match headers.get("authorization").and_then(|v| v.to_str().ok()) {
        Some("Bearer fixture-a") => "owner-a",
        Some("Bearer fixture-b") => "owner-b",
        _ => return failure(StatusCode::UNAUTHORIZED, "UNAUTHORIZED"),
    };
    let Some(business) = headers
        .get("x-business-id")
        .and_then(|v| v.to_str().ok()?.parse::<Uuid>().ok())
    else {
        return failure(StatusCode::BAD_REQUEST, "INVALID_CONTEXT");
    };
    match service::list(&state.pool, subject, business).await {
        Ok(Some(products)) => Json(products).into_response(),
        Ok(None) => failure(StatusCode::FORBIDDEN, "FORBIDDEN"),
        Err(_) => {
            tracing::error!(%request_id,"catalog read failed");
            failure(StatusCode::INTERNAL_SERVER_ERROR, "DB_ERROR")
        }
    }
}
pub use repository::restricted;
