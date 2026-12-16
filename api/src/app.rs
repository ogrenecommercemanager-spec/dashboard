use axum::{
    extract::State,
    http::StatusCode,
    routing::{get, post},
    Router,
};
use std::time::Duration;

use crate::{
    businesses::{handlers, repository},
    state::AppState,
};

pub fn create_router(state: AppState) -> Router {
    configure(state, None)
}
pub fn owner_router(state: AppState, verifier: crate::firebase::Verifier) -> Router {
    configure(state, Some(verifier))
}
fn configure(state: AppState, verifier: Option<crate::firebase::Verifier>) -> Router {
    let router = Router::new();
    let router = if state.local_only {
        router
            .route("/v1/orders", post(crate::orders::create))
            .route(
                "/v1/products",
                get(crate::catalog::list).post(crate::catalog::create),
            )
            .route(
                "/v1/products/{id}",
                axum::routing::patch(crate::catalog::update),
            )
    } else {
        router
    };
    let router = if let Some(auth) = verifier {
        assert!(state.local_only);
        router
            .route(
                "/v1/agent-grants",
                get(crate::agents::state).post(crate::agents::grant),
            )
            .route(
                "/v1/agent-grants/{id}",
                axum::routing::delete(crate::agents::revoke),
            )
            .route("/v1/agent-mode", post(crate::agents::mode))
            .route("/v1/agent/description-drafts", post(crate::agents::draft))
            .route("/v1/memberships", get(crate::team::members))
            .route(
                "/v1/memberships/{id}",
                axum::routing::patch(crate::team::change).delete(crate::team::remove),
            )
            .route(
                "/v1/ownership",
                get(crate::team::owners).post(crate::team::appoint),
            )
            .route(
                "/v1/me",
                get(crate::onboarding::me).delete(crate::team::close),
            )
            .route(
                "/v1/businesses",
                get(crate::onboarding::list).post(crate::onboarding::create),
            )
            .route(
                "/v1/invitations",
                get(crate::team::list).post(crate::team::invite),
            )
            .route("/v1/invitations/accept", post(crate::team::accept))
            .layer(axum::Extension(auth))
    } else {
        router
            .route("/v1/dev/seed-business", post(handlers::seed_business))
            .route("/v1/dev/businesses/{id}", get(handlers::get_business))
    };
    router
        .route("/healthz", get(|| async { "ok" }))
        .route("/readyz", get(database_readiness))
        .layer(axum::middleware::from_fn(crate::error::trace))
        .with_state(state)
}

async fn database_readiness(State(state): State<AppState>) -> StatusCode {
    let _timer = crate::telemetry::stage(crate::telemetry::Stage::Database);
    match tokio::time::timeout(
        Duration::from_secs(2),
        repository::check_read_access(&state.pool),
    )
    .await
    {
        Ok(Ok(())) => StatusCode::OK,
        _ => StatusCode::SERVICE_UNAVAILABLE,
    }
}
