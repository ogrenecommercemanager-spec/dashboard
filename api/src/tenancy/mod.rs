mod repository;
use crate::error::{rejection, RequestId};
use crate::state::AppState;
use axum::{
    http::{HeaderMap, StatusCode},
    response::Response,
};
pub use repository::{is_active_owner, restricted, set_context};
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
        let request_id = parts
            .extensions
            .get::<RequestId>()
            .expect("request trace layer")
            .0;
        let subject = match headers.get("authorization").and_then(|v| v.to_str().ok()) {
            Some("Bearer fixture-a") => "owner-a",
            Some("Bearer fixture-b") => "owner-b",
            _ => return Err(rejection(StatusCode::UNAUTHORIZED, "UNAUTHORIZED")),
        };
        let business = headers
            .get("x-business-id")
            .and_then(|v| v.to_str().ok()?.parse().ok())
            .ok_or_else(|| rejection(StatusCode::BAD_REQUEST, "INVALID_INPUT"))?;
        Ok(Self {
            subject,
            business,
            request_id,
        })
    }
}
