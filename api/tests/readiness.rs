use axum::{
    body::Body,
    http::{Request, StatusCode},
};
use platform_api::{app::create_router, state::AppState};
use sqlx::PgPool;
use tower::ServiceExt;

#[sqlx::test(migrations = "./migrations")]
async fn readiness_requires_database_access(pool: PgPool) {
    let app = create_router(AppState {
        pool: pool.clone(),
        local_only: false,
    });
    let request = || {
        Request::builder()
            .uri("/readyz")
            .body(Body::empty())
            .unwrap()
    };

    let ready = app.clone().oneshot(request()).await.unwrap();
    assert_eq!(ready.status(), StatusCode::OK);

    pool.close().await;
    let unavailable = app.oneshot(request()).await.unwrap();
    assert_eq!(unavailable.status(), StatusCode::SERVICE_UNAVAILABLE);
}
