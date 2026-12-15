use axum::{
    body::{to_bytes, Body},
    http::Request,
};
use platform_api::{app::create_router, state::AppState};
use serde_json::{json, Value};
use sqlx::{postgres::PgPoolOptions, PgPool};
use tower::ServiceExt;

const A: &str = "10000000-0000-4000-8000-000000000001";
const B: &str = "10000000-0000-4000-8000-000000000002";

#[sqlx::test(migrations = "./migrations")]
async fn catalog_isolation(admin: PgPool) {
    sqlx::raw_sql(include_str!("../local/runtime.sql"))
        .execute(&admin)
        .await
        .unwrap();
    sqlx::raw_sql(include_str!("../local/fixtures.sql"))
        .execute(&admin)
        .await
        .unwrap();
    let options = admin
        .connect_options()
        .as_ref()
        .clone()
        .username("platform_runtime")
        .password("local_runtime_only");
    let pool = PgPoolOptions::new()
        .max_connections(1)
        .connect_with(options)
        .await
        .unwrap();
    assert!(platform_api::restricted(&pool).await.unwrap());
    assert!(!platform_api::restricted(&admin).await.unwrap());
    let demo = create_router(AppState {
        pool: pool.clone(),
        local_only: true,
    })
    .oneshot(
        Request::builder()
            .uri(format!("/v1/dev/businesses/{A}"))
            .body(Body::empty())
            .unwrap(),
    )
    .await
    .unwrap();
    assert_eq!(demo.status(), 404);
    let get = |token: &str, business: &str, local_only| {
        let app = create_router(AppState {
            pool: pool.clone(),
            local_only,
        });
        let mut req = Request::builder().uri("/v1/products");
        if !token.is_empty() {
            req = req.header("authorization", format!("Bearer {token}"));
        }
        if !business.is_empty() {
            req = req.header("x-business-id", business);
        }
        async move {
            let response = app.oneshot(req.body(Body::empty()).unwrap()).await.unwrap();
            let status = response.status().as_u16();
            let body = to_bytes(response.into_body(), 4096).await.unwrap();
            (
                status,
                serde_json::from_slice::<Value>(&body).unwrap_or_default(),
            )
        }
    };
    assert_eq!(
        get("fixture-a", A, true).await,
        (
            200,
            json!([{"name":"Cedar Candle","slug":"cedar-candle","id":"40000000-0000-4000-8000-000000000001"}])
        )
    );
    let count = "SELECT count(*) FROM products";
    assert_eq!(
        sqlx::query_scalar::<_, i64>(count)
            .fetch_one(&pool)
            .await
            .unwrap(),
        0
    );
    assert_eq!(get("fixture-b", B, true).await, (200, json!([])));
    for (token, business, status) in [
        ("fixture-a", B, 403),
        ("fixture-b", A, 403),
        ("", A, 401),
        ("unknown", A, 401),
        ("fixture-a", "", 400),
    ] {
        let (actual, error) = get(token, business, true).await;
        assert_eq!(actual, status);
        assert!(error["request_id"].is_string());
        assert!(!error.to_string().contains(A));
    }
    assert_eq!(get("fixture-a", A, false).await.0, 404);
    // No API filter here. The database policy alone must enforce both dimensions.
    let pid = "SELECT pg_backend_pid()";
    let backend: i32 = sqlx::query_scalar(pid).fetch_one(&pool).await.unwrap();
    for (subject, scope, expected) in [("owner-a", A, 1), ("owner-a", B, 0), ("owner-b", A, 0)] {
        let mut tx = pool.begin().await.unwrap();
        sqlx::query(
            "SELECT set_config('app.subject',$1,true), set_config('app.business_id',$2,true)",
        )
        .bind(subject)
        .bind(scope)
        .execute(&mut *tx)
        .await
        .unwrap();
        assert_eq!(
            sqlx::query_scalar::<_, i64>(count)
                .fetch_one(&mut *tx)
                .await
                .unwrap(),
            expected
        );
        tx.rollback().await.unwrap();
        assert_eq!(
            sqlx::query_scalar::<_, i32>(pid)
                .fetch_one(&pool)
                .await
                .unwrap(),
            backend
        );
        assert_eq!(
            sqlx::query_scalar::<_, i64>(count)
                .fetch_one(&pool)
                .await
                .unwrap(),
            0
        );
    }
    let writable: bool = sqlx::query_scalar(
        "SELECT has_table_privilege(current_user,'products','INSERT,UPDATE,DELETE')",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(!writable);
    sqlx::query("UPDATE memberships SET status='revoked' WHERE business_id=$1::text::uuid")
        .bind(A)
        .execute(&admin)
        .await
        .unwrap();
    assert_eq!(get("fixture-a", A, true).await.0, 403);
    pool.close().await;
}
