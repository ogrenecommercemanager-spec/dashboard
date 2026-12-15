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

#[sqlx::test(migrations = "./migrations")]
async fn database_failures_have_safe_correlated_responses(pool: PgPool) {
    use axum::body::to_bytes;
    use serde_json::{json, Value};
    use uuid::Uuid;
    let app = create_router(AppState {
        pool: pool.clone(),
        local_only: true,
    });
    pool.close().await;
    let product = Uuid::new_v4();
    let supplied = Uuid::new_v4();
    let mut seen = std::collections::HashSet::new();
    for (method, path, input) in [
        ("GET", "/v1/products".to_owned(), json!(null)),
        (
            "POST",
            "/v1/products".to_owned(),
            json!({"name":"Example","slug":"example"}),
        ),
        (
            "PATCH",
            format!("/v1/products/{product}"),
            json!({"name":"Example"}),
        ),
        (
            "POST",
            "/v1/orders".to_owned(),
            json!({"items":[{"product_id":product,"quantity":1}]}),
        ),
    ] {
        let request = Request::builder()
            .method(method)
            .uri(path)
            .header("content-type", "application/json")
            .header("authorization", "Bearer fixture-a")
            .header("x-business-id", Uuid::new_v4().to_string())
            .header("x-request-id", supplied.to_string())
            .header("idempotency-key", Uuid::new_v4().to_string())
            .body(Body::from(input.to_string()))
            .unwrap();
        let response = app.clone().oneshot(request).await.unwrap();
        assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);
        let id = Uuid::parse_str(response.headers()["x-request-id"].to_str().unwrap()).unwrap();
        assert_ne!(id, supplied);
        assert!(seen.insert(id));
        let bytes = to_bytes(response.into_body(), 1024).await.unwrap();
        let error: Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(
            error,
            json!({"code":"DB_ERROR","message":"Internal Server Error","request_id":id})
        );
    }
}
