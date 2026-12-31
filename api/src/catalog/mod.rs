mod repository;
mod service;
use crate::state::AppState;
use axum::{
    extract::{
        rejection::{JsonRejection, QueryRejection},
        Path, Query, State,
    },
    http::StatusCode,
    response::{IntoResponse, Response},
    Json,
};
pub(crate) use service::publish_first;

use service::{Changes, Failure};
use uuid::Uuid;

use crate::tenancy::Context;
fn failure(id: Uuid, error: Failure) -> Response {
    let (status, code) = match error {
        Failure::Invalid => (StatusCode::BAD_REQUEST, "INVALID_INPUT"),
        Failure::Forbidden => (StatusCode::FORBIDDEN, "FORBIDDEN"),
        Failure::Missing => (StatusCode::NOT_FOUND, "NOT_FOUND"),
        Failure::Duplicate => (StatusCode::CONFLICT, "DUPLICATE_SLUG"),
        Failure::ProductConflict => (StatusCode::CONFLICT, "PRODUCT_CONFLICT"),
        Failure::Conflict => (StatusCode::CONFLICT, "INVENTORY_CONFLICT"),
        Failure::Database => {
            tracing::error!(request_id=%id,"catalog operation failed");
            (StatusCode::INTERNAL_SERVER_ERROR, "DB_ERROR")
        }
    };
    crate::error::rejection(status, code)
}

pub async fn list(
    State(state): State<AppState>,
    ctx: Context,
    query: Result<Query<service::Page>, QueryRejection>,
) -> Response {
    let Ok(Query(page)) = query else {
        return failure(ctx.request_id, Failure::Invalid);
    };
    match service::list(&state.pool, &ctx.subject, ctx.business, page).await {
        Ok((products, next)) => {
            let mut response = Json(products).into_response();
            if let Some(id) = next {
                response
                    .headers_mut()
                    .insert("x-next-cursor", id.to_string().parse().unwrap());
            }
            response
        }
        Err(e) => failure(ctx.request_id, e),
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
        &ctx.subject,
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
            (status, Json(product)).into_response()
        }
        Err(e) => failure(ctx.request_id, e),
    }
}

pub async fn listing(
    State(state): State<AppState>,
    axum::Extension(id): axum::Extension<crate::error::RequestId>,
    query: Result<Query<service::Listing>, QueryRejection>,
) -> Response {
    let result = match query {
        Ok(Query(input)) => service::listing(&state.pool, input).await,
        Err(_) => Err(Failure::Invalid),
    };
    let response = match result {
        Ok(product) => Json(product).into_response(),
        Err(error) => failure(id.0, error),
    };
    ([(axum::http::header::CACHE_CONTROL, "no-store")], response).into_response()
}

pub async fn inventory(
    State(state): State<AppState>,
    ctx: Context,
    Path(id): Path<String>,
) -> Response {
    stock_response(state, ctx, id, None).await
}

pub async fn adjust(
    State(state): State<AppState>,
    ctx: Context,
    Path(id): Path<String>,
    input: Result<Json<service::Adjustment>, JsonRejection>,
) -> Response {
    let Ok(Json(change)) = input else {
        return failure(ctx.request_id, Failure::Invalid);
    };
    stock_response(state, ctx, id, Some(change)).await
}

async fn stock_response(
    state: AppState,
    ctx: Context,
    id: String,
    input: Option<service::Adjustment>,
) -> Response {
    let Ok(id) = id.parse() else {
        return failure(ctx.request_id, Failure::Invalid);
    };
    match service::inventory(&state.pool, &ctx, id, input).await {
        Ok(snapshot) => (
            [(axum::http::header::CACHE_CONTROL, "no-store")],
            Json(snapshot),
        )
            .into_response(),
        Err(error) => failure(ctx.request_id, error),
    }
}
