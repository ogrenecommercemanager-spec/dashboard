mod repository;
use crate::state::AppState;
use axum::{
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
pub use repository::{is_active_owner, restricted, set_context};
use serde_json::json;
use uuid::Uuid;
pub(crate) struct Context {
    pub subject: &'static str,
    pub business: Uuid,
    pub request_id: Uuid,
}

impl axum::extract::FromRequestParts<AppState> for Context {
    type Rejection = Response;
    async fn from_request_parts(
        parts: &mut axum::http::request::Parts,
        _: &AppState,
    ) -> Result<Self, Response> {
        let headers: &HeaderMap = &parts.headers;
        let request_id = Uuid::new_v4();
        let subject = match headers.get("authorization").and_then(|v| v.to_str().ok()) {
            Some("Bearer fixture-a") => "owner-a",
            Some("Bearer fixture-b") => "owner-b",
            _ => return Err((
                StatusCode::UNAUTHORIZED,
                Json(
                    json!({"code":"UNAUTHORIZED","message":"Unauthorized","request_id":request_id}),
                ),
            )
                .into_response()),
        };
        let business = headers
            .get("x-business-id")
            .and_then(|v| v.to_str().ok()?.parse().ok())
            .ok_or_else(|| (StatusCode::BAD_REQUEST, Json(json!({"code":"INVALID_INPUT","message":"Bad Request","request_id":request_id}))).into_response())?;
        Ok(Self {
            subject,
            business,
            request_id,
        })
    }
}
