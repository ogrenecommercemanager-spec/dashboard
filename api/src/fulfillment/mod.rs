mod repository;
pub(crate) mod service;
use crate::{error::ApiResult, state::AppState, tenancy::Context};
use axum::{
    extract::{rejection::JsonRejection, Path, State},
    http::header,
    response::IntoResponse,
    Json,
};

pub async fn read(
    State(s): State<AppState>,
    c: Context,
    Path(id): Path<String>,
) -> ApiResult<impl IntoResponse> {
    let result = service::run(
        &s.pool,
        c,
        id.parse().map_err(|_| service::invalid())?,
        None,
    )
    .await?;
    Ok(([(header::CACHE_CONTROL, "no-store")], Json(result)))
}
pub async fn record(
    State(s): State<AppState>,
    c: Context,
    Path(id): Path<String>,
    body: Result<Json<service::Change>, JsonRejection>,
) -> ApiResult<impl IntoResponse> {
    let Json(input) = body.map_err(|_| service::invalid())?;
    let result = service::run(
        &s.pool,
        c,
        id.parse().map_err(|_| service::invalid())?,
        Some(input),
    )
    .await?;
    Ok(([(header::CACHE_CONTROL, "no-store")], Json(result)))
}
