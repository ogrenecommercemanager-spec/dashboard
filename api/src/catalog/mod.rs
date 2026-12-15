mod repository;
mod service;
use crate::state::AppState;
use axum::{
    extract::{rejection::JsonRejection, Path, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    Json,
};

use serde_json::json;
use service::{Changes, Failure};
use uuid::Uuid;

use crate::tenancy::Context;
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
