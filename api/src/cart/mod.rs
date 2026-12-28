pub(crate) use service::{totals, Review};
mod repository;
mod service;
use crate::{
    error::{ApiResult, RequestId},
    state::AppState,
};
use axum::{
    extract::{rejection::JsonRejection, State},
    http::{header, HeaderMap, StatusCode},
    response::IntoResponse,
    Extension, Json,
};
use uuid::Uuid;

pub async fn review(
    State(s): State<AppState>,
    body: Result<Json<service::Item>, JsonRejection>,
) -> ApiResult<impl IntoResponse> {
    let Json(item) = body.map_err(|_| service::invalid())?;
    Ok((
        [(header::CACHE_CONTROL, "no-store")],
        Json(service::review(&s.pool, item).await?),
    ))
}

pub async fn confirm(
    State(s): State<AppState>,
    Extension(request): Extension<RequestId>,
    headers: HeaderMap,
    body: Result<Json<service::Review>, JsonRejection>,
) -> ApiResult<impl IntoResponse> {
    let mut keys = headers.get_all("idempotency-key").iter();
    let key = keys
        .next()
        .and_then(|v| v.to_str().ok()?.parse::<Uuid>().ok())
        .filter(|key| key.get_version_num() == 4 && keys.next().is_none())
        .ok_or_else(service::invalid)?;
    let Json(input) = body.map_err(|_| service::invalid())?;
    let draft = service::confirm(&s.pool, request.0, key, input).await?;
    Ok((
        StatusCode::CREATED,
        [(header::CACHE_CONTROL, "no-store")],
        Json(draft),
    ))
}
