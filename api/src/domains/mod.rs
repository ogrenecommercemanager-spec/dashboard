//! Disposable local registrar simulation. No provider is installed at startup.
mod model;
mod repository;
mod service;
use crate::{state::AppState, storefronts::LocalProvider, tenancy::Context};
use axum::{
    extract::{rejection::JsonRejection, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    Extension, Json,
};
use model::Command;

#[derive(Debug)]
enum Failure {
    Invalid,
    Forbidden,
    Conflict,
    Unavailable,
    Database,
}
impl From<sqlx::Error> for Failure {
    fn from(e: sqlx::Error) -> Self {
        if e.as_database_error()
            .is_some_and(|d| d.is_unique_violation())
        {
            Self::Conflict
        } else {
            Self::Database
        }
    }
}
pub(crate) async fn manage(
    State(state): State<AppState>,
    ctx: Context,
    provider: Option<Extension<LocalProvider>>,
    input: Result<Json<Command>, JsonRejection>,
) -> Response {
    let Ok(Json(command)) = input else {
        return crate::error::rejection(StatusCode::BAD_REQUEST, "INVALID_INPUT");
    };
    let (status, code) = match service::run(&state.pool, &ctx, provider.map(|p| p.0), command).await
    {
        Ok(view) => return Json(view).into_response(),
        Err(Failure::Forbidden) => (StatusCode::FORBIDDEN, "FORBIDDEN"),
        Err(Failure::Invalid) => (StatusCode::BAD_REQUEST, "INVALID_INPUT"),
        Err(Failure::Conflict) => (StatusCode::CONFLICT, "DOMAIN_CONFLICT"),
        Err(Failure::Unavailable) => (StatusCode::SERVICE_UNAVAILABLE, "DOMAIN_PROVIDER_DISABLED"),
        Err(Failure::Database) => (StatusCode::INTERNAL_SERVER_ERROR, "DB_ERROR"),
    };
    crate::error::rejection(status, code)
}
