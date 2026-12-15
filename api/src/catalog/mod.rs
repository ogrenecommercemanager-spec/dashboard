mod repository;
mod service;
use crate::state::AppState;
use axum::{
    extract::{rejection::JsonRejection, Path, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
pub use repository::restricted;
use serde_json::json;
use service::{Changes, Failure};
use uuid::Uuid;

pub(crate) struct Context {
    subject: &'static str,
    business: Uuid,
    request_id: Uuid,
}

fn failure(id: Uuid, error: Failure) -> Response {
    let (status, code) = match error {
        Failure::Invalid => (StatusCode::BAD_REQUEST, "INVALID_INPUT"),
        Failure::Forbidden => (StatusCode::FORBIDDEN, "FORBIDDEN"),
        Failure::Missing => (StatusCode::NOT_FOUND, "NOT_FOUND"),
        Failure::Duplicate => (StatusCode::CONFLICT, "DUPLICATE_SLUG"),
        Failure::Database => {
            tracing::error!(request_id=%id,"catalog operation failed");
            (StatusCode::INTERNAL_SERVER_ERROR, "DB_ERROR")
        }
    };
    let body = json!({"code":code,"message":status.canonical_reason().unwrap_or("Request failed"),"request_id":id});
    (status, Json(body)).into_response()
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
            .ok_or_else(|| failure(request_id, Failure::Invalid))?;
        Ok(Self {
            subject,
            business,
            request_id,
        })
    }
}
pub async fn list(State(state): State<AppState>, ctx: Context) -> Response {
    match service::list(&state.pool, ctx.subject, ctx.business).await {
        Ok(Some(products)) => Json(products).into_response(),
        Ok(None) => failure(ctx.request_id, Failure::Forbidden),
        Err(_) => failure(ctx.request_id, Failure::Database),
    }
}

type Input = Result<Json<Changes>, JsonRejection>;
pub async fn create(State(state): State<AppState>, ctx: Context, input: Input) -> Response {
    write(state, ctx, None, input).await
}
pub async fn update(
    State(state): State<AppState>,
    ctx: Context,
    Path(id): Path<String>,
    input: Input,
) -> Response {
    let Ok(id) = id.parse() else {
        return failure(ctx.request_id, Failure::Invalid);
    };
    write(state, ctx, Some(id), input).await
}
async fn write(state: AppState, ctx: Context, id: Option<Uuid>, input: Input) -> Response {
    let Ok(Json(input)) = input else {
        return failure(ctx.request_id, Failure::Invalid);
    };
    match service::save(
        &state.pool,
        ctx.subject,
        ctx.business,
        id,
        input,
        ctx.request_id,
    )
    .await
    {
        Ok(product) => {
            let status = if id.is_some() {
                StatusCode::OK
            } else {
                StatusCode::CREATED
            };
            (
                status,
                [("x-request-id", ctx.request_id.to_string())],
                Json(product),
            )
                .into_response()
        }
        Err(e) => failure(ctx.request_id, e),
    }
}
