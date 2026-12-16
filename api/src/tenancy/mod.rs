mod repository;
use crate::{
    error::{rejection, RequestId},
    firebase::Verifier,
    state::AppState,
};
use axum::{
    extract::FromRequestParts,
    http::{request::Parts, StatusCode},
    response::Response,
};
pub use repository::{is_active_owner, restricted, set_context};
use uuid::Uuid;

pub(crate) struct Identity {
    pub uid: String,
    pub provider: &'static str,
    pub request_id: Uuid,
}
impl FromRequestParts<AppState> for Identity {
    type Rejection = Response;
    async fn from_request_parts(parts: &mut Parts, _: &AppState) -> Result<Self, Response> {
        let denied = || rejection(StatusCode::UNAUTHORIZED, "UNAUTHORIZED");
        let mut values = parts.headers.get_all("authorization").iter();
        let token = values
            .next()
            .and_then(|v| v.to_str().ok()?.strip_prefix("Bearer "))
            .ok_or_else(denied)?;
        if values.next().is_some() {
            return Err(denied());
        }
        let request_id = parts.extensions.get::<RequestId>().expect("trace layer").0;
        let (uid, provider) = if let Some(verifier) = parts.extensions.get::<Verifier>() {
            let start = std::time::Instant::now();
            let result = verifier.verify(token).await;
            tracing::info!(%request_id,elapsed_ms=start.elapsed().as_millis() as u64,accepted=result.is_ok(),"identity verification");
            result.map_err(|e| match e {
                crate::firebase::Failure::Invalid => denied(),
                crate::firebase::Failure::Unavailable => {
                    rejection(StatusCode::SERVICE_UNAVAILABLE, "UNAVAILABLE")
                }
            })?
        } else {
            let name = match token {
                "fixture-a" => "owner-a",
                "fixture-b" => "owner-b",
                _ => return Err(denied()),
            };
            (name.to_owned(), "local")
        };
        Ok(Self {
            uid,
            provider,
            request_id,
        })
    }
}
pub(crate) struct Context {
    pub subject: Identity,
    pub business: Uuid,
    pub request_id: Uuid,
}
impl FromRequestParts<AppState> for Context {
    type Rejection = Response;
    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, Response> {
        let subject = Identity::from_request_parts(parts, state).await?;
        let business = parts
            .headers
            .get("x-business-id")
            .and_then(|v| v.to_str().ok()?.parse().ok())
            .ok_or_else(|| rejection(StatusCode::BAD_REQUEST, "INVALID_INPUT"))?;
        Ok(Self {
            request_id: subject.request_id,
            subject,
            business,
        })
    }
}
