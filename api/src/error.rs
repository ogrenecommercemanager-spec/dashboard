use axum::{
    extract::{MatchedPath, Request},
    http::{header, Method, StatusCode},
    middleware::Next,
    response::{IntoResponse, Response},
    Extension, Json,
};
use std::time::Instant;
use uuid::Uuid;

#[derive(Clone, Copy)]
pub(crate) struct RequestId(pub Uuid);

#[derive(Clone, Copy)]
pub struct ApiError {
    status: StatusCode,
    code: &'static str,
    message: &'static str,
}

pub type ApiResult<T> = Result<T, ApiError>;

pub fn error(status: StatusCode, code: &'static str, message: &'static str) -> ApiError {
    ApiError {
        status,
        code,
        message,
    }
}

pub fn rejection(status: StatusCode, code: &'static str) -> Response {
    error(
        status,
        code,
        status.canonical_reason().unwrap_or("Request failed"),
    )
    .into_response()
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (self.status, Extension(self)).into_response()
    }
}

// Render errors at the router boundary, including extractor and routing failures.
// Never log a raw URL, credential, body, or database diagnostic.
pub async fn trace(request: Request, next: Next) -> Response {
    crate::telemetry::TRACE
        .scope(Default::default(), traced(request, next))
        .await
}
async fn traced(mut request: Request, next: Next) -> Response {
    let start = Instant::now();
    let id = Uuid::new_v4();
    request.extensions_mut().insert(RequestId(id));
    let method = request.method().clone();
    let route = request.extensions().get::<MatchedPath>().cloned();
    let mut response = next.run(request).await;
    let status = response.status();
    let mut code_label = "OK";
    if status.is_client_error() || status.is_server_error() {
        let code = match status {
            StatusCode::NOT_FOUND => "NOT_FOUND",
            StatusCode::METHOD_NOT_ALLOWED => "METHOD_NOT_ALLOWED",
            StatusCode::SERVICE_UNAVAILABLE => "UNAVAILABLE",
            _ if status.is_server_error() => "INTERNAL_ERROR",
            _ => "INVALID_INPUT",
        };
        let fallback = error(
            status,
            code,
            status.canonical_reason().unwrap_or("Request failed"),
        );
        let safe = response.extensions().get::<ApiError>().unwrap_or(&fallback);
        code_label = safe.code;
        let body =
            Json(serde_json::json!({"code":safe.code,"message":safe.message,"request_id":id}));
        let mut rendered = (status, body).into_response();
        if let Some(allow) = response.headers().get(header::ALLOW) {
            rendered.headers_mut().insert(header::ALLOW, allow.clone());
        }
        if method == Method::HEAD {
            *rendered.body_mut() = axum::body::Body::empty();
        }
        response = rendered;
    }
    response
        .headers_mut()
        .insert("x-request-id", id.to_string().parse().unwrap());
    crate::telemetry::finish(
        id,
        method.as_str(),
        route.as_ref().map_or("unmatched", MatchedPath::as_str),
        status.as_u16(),
        code_label,
        start,
    );
    response
}
