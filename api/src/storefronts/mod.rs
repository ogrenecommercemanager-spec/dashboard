//! Local-only. No adapter is installed by normal server startup.
mod repository;
mod service;

use crate::{state::AppState, tenancy::Context};
use axum::{
    extract::State,
    http::StatusCode,
    response::{IntoResponse, Response},
    Extension, Json,
};
use uuid::Uuid;

#[derive(Clone)]
pub struct LocalProvider {
    pub preview_port: u16,
    pub adapter_port: u16,
    pub capability: Uuid,
}

pub(crate) async fn provision(
    State(state): State<AppState>,
    ctx: Context,
    adapter: Option<Extension<LocalProvider>>,
) -> Response {
    use service::Failure::*;
    let (status, code) = match service::run(&state.pool, &ctx, adapter.map(|ext| ext.0)).await {
        Ok(record) => return Json(record).into_response(),
        Err(Forbidden) => (StatusCode::FORBIDDEN, "FORBIDDEN"),
        Err(Unavailable) => (StatusCode::SERVICE_UNAVAILABLE, "PREVIEW_UNAVAILABLE"),
        Err(Conflict) => (StatusCode::CONFLICT, "RELEASE_CONFLICT"),
        Err(Database) => (StatusCode::INTERNAL_SERVER_ERROR, "DB_ERROR"),
    };
    crate::error::rejection(status, code)
}

pub(crate) async fn recovery(
    State(state): State<AppState>,
    ctx: Context,
    adapter: Option<Extension<LocalProvider>>,
) -> Response {
    handle_recovery(state, ctx, adapter, None).await
}

pub(crate) async fn restore(
    State(state): State<AppState>,
    ctx: Context,
    adapter: Option<Extension<LocalProvider>>,
    input: Result<Json<service::RecoveryRequest>, axum::extract::rejection::JsonRejection>,
) -> Response {
    let Ok(Json(request)) = input else {
        return crate::error::rejection(StatusCode::BAD_REQUEST, "INVALID_INPUT");
    };
    handle_recovery(state, ctx, adapter, Some(request)).await
}

async fn handle_recovery(
    state: AppState,
    ctx: Context,
    adapter: Option<Extension<LocalProvider>>,
    request: Option<service::RecoveryRequest>,
) -> Response {
    use service::Failure::*;
    let (status, code) =
        match service::recovery(&state.pool, &ctx, adapter.map(|e| e.0), request).await {
            Ok(view) => {
                return (
                    [(axum::http::header::CACHE_CONTROL, "no-store")],
                    Json(view),
                )
                    .into_response()
            }
            Err(Forbidden) => (StatusCode::FORBIDDEN, "FORBIDDEN"),
            Err(Conflict) => (StatusCode::CONFLICT, "RELEASE_CONFLICT"),
            Err(Unavailable) => (StatusCode::SERVICE_UNAVAILABLE, "RECOVERY_UNAVAILABLE"),
            Err(Database) => (StatusCode::INTERNAL_SERVER_ERROR, "DB_ERROR"),
        };
    crate::error::rejection(status, code)
}
