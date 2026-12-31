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
            .route("/v1/domains", post(crate::domains::manage))
            .route(
                "/v1/storefronts/recovery",
                get(crate::storefronts::recovery).post(crate::storefronts::restore),
            )
            .route("/v1/storefronts", post(crate::storefronts::provision))
            .route("/v1/storefront/product", get(crate::catalog::listing))
            .route(
                "/v1/products/{id}/inventory",
                get(crate::catalog::inventory).patch(crate::catalog::adjust),
            )
            .route(
                "/v1/notifications/ios",
                post(crate::notifications::push::save),
            )
            .route("/v1/cart", post(crate::cart::review))
            .route("/v1/cart/drafts", post(crate::cart::confirm))
            .route(
                "/v1/orders/{id}/fulfillment",
                get(crate::fulfillment::read).post(crate::fulfillment::record),
            )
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
        let router = router
            .route(
                "/v1/pricing",
                get(crate::pricing::read).post(crate::pricing::write),
            )
            .route("/v1/trial/extensions", post(crate::pricing::extend))
            .route(
                "/v1/billing/setup",
                get(crate::pricing::billing_status).post(crate::pricing::billing_setup),
            )
            .route(
                "/v1/billing/monthly",
                get(crate::pricing::history).post(crate::pricing::schedule),
            )
            .route("/v1/statements", post(crate::pricing::statement))
            .route("/v1/merchant-transfers", post(crate::pricing::transfer))
            .route("/v1/refunds", post(crate::checkout::refund_order))
            .route("/v1/checkout", post(crate::checkout::start))
            .route(
                "/v1/billing/webhooks",
                post(crate::checkout::invoice_webhook),
            )
            .route("/v1/checkout/webhooks", post(crate::checkout::webhook))
            .route("/v1/stripe/status", get(crate::connect::status))
            .route("/v1/stripe/onboarding-link", post(crate::connect::link))
            .route("/v1/payments/webhooks", post(crate::connect::webhook));
        router
            .route(
                "/v1/agent-grants",
                get(crate::agents::state).post(crate::agents::grant),
            )
            .route(
                "/v1/agent-grants/{id}",
                axum::routing::delete(crate::agents::revoke),
            )
            .route(
                "/v1/agent-reviews",
                get(crate::agents::reviews).post(crate::agents::decide),
            )
            .route("/v1/agent-mode", post(crate::agents::mode))
            .route("/v1/agent/description-drafts", post(crate::agents::draft))
            .route(
                "/v1/onboarding/challenge",
                post(crate::onboarding::challenge),
            )
            .route(
                "/v1/onboarding/catalog-drafts",
                get(crate::onboarding::latest).post(crate::onboarding::draft),
            )
            .route("/v1/onboarding/launch", post(crate::onboarding::launch))
            .route("/v1/onboarding/start", post(crate::onboarding::start))
            .route("/v1/onboarding/state", get(crate::onboarding::state))
            .route(
                "/v1/onboarding/steps/{step}/complete",
                post(crate::onboarding::complete),
            )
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
