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
    let version: uuid::Uuid =
        sqlx::query_scalar("SELECT version FROM products WHERE slug='cedar-candle'")
            .fetch_one(&admin)
            .await
            .unwrap();
    assert_eq!(
        get("fixture-a", A, true).await,
        (
            200,
            json!([{"version":version,"name":"Cedar Candle","unit_price_minor":1800,"currency":"USD","slug":"cedar-candle","id":"40000000-0000-4000-8000-000000000001"}])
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
    let can_delete: bool =
        sqlx::query_scalar("SELECT has_table_privilege(current_user,'products','DELETE')")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert!(!can_delete);
    check_writes(&pool, &admin).await;
    sqlx::query("UPDATE memberships SET status='revoked' WHERE business_id=$1::text::uuid")
        .bind(A)
        .execute(&admin)
        .await
        .unwrap();
    assert_eq!(get("fixture-a", A, true).await.0, 403);
    assert_eq!(
        write(
            &pool,
            "fixture-a",
            A,
            "/v1/products",
            json!({"name":"Denied","slug":"denied"})
        )
        .await
        .0,
        403
    );
    pool.close().await;
}

async fn write(
    pool: &PgPool,
    token: &str,
    business: &str,
    path: &str,
    body: Value,
) -> (u16, Value, String) {
    let app = create_router(AppState {
        pool: pool.clone(),
        local_only: true,
    });
    let res = app
        .oneshot(
            Request::builder()
                .method(if path == "/v1/products" {
                    "POST"
                } else {
                    "PATCH"
                })
                .uri(path)
                .header("content-type", "application/json")
                .header("authorization", format!("Bearer {token}"))
                .header("x-business-id", business)
                .body(Body::from(body.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    let status = res.status().as_u16();
    let request = res
        .headers()
        .get("x-request-id")
        .map(|v| v.to_str().unwrap().to_owned())
        .unwrap_or_default();
    let bytes = to_bytes(res.into_body(), 4096).await.unwrap();
    (status, serde_json::from_slice(&bytes).unwrap(), request)
}

async fn check_writes(pool: &PgPool, admin: &PgPool) {
    let path = "/v1/products";
    let input = json!({"name":" Sage ","slug":"sage"});
    for bad in [
        json!({"name":" ","slug":"sage"}),
        json!({"name":"Sage","slug":"bad--slug"}),
        json!({"name":"Sage"}),
        json!({"name":"Sage","slug":"sage","business_id":B}),
    ] {
        assert_eq!(write(pool, "fixture-a", A, path, bad).await.0, 400);
    }
    assert_eq!(
        write(pool, "fixture-b", A, path, input.clone()).await.0,
        403
    );
    let (status, created, first) = write(pool, "fixture-a", A, path, input.clone()).await;
    assert_eq!(status, 201, "{created}");
    assert_eq!(created["name"], "Sage");
    let item = format!("{path}/{}", created["id"].as_str().unwrap());
    assert_eq!(
        write(pool, "fixture-a", A, path, input.clone()).await.0,
        409
    );
    assert_eq!(write(pool, "fixture-b", B, path, input).await.0, 201);
    assert_eq!(
        write(pool, "fixture-b", B, &item, json!({"name":"Other"}))
            .await
            .0,
        404
    );
    for bad in [
        json!({}),
        json!({"expected_version":null,"name":"Invalid"}),
        json!({"slug":null}),
        json!({"name":null}),
        json!({"id":A}),
    ] {
        assert_eq!(write(pool, "fixture-a", A, &item, bad).await.0, 400);
    }
    assert_eq!(
        write(pool, "fixture-a", A, &item, json!({"slug":"cedar-candle"}))
            .await
            .0,
        409
    );
    let (status, updated, second) =
        write(pool, "fixture-a", A, &item, json!({"name":"Wild Sage"})).await;
    assert_eq!(status, 200);
    assert_ne!(created["version"], updated["version"]);
    let (status, stale, _) = write(
        pool,
        "fixture-a",
        A,
        &item,
        json!({"expected_version":created["version"],"name":"Stale"}),
    )
    .await;
    assert_eq!(status, 409);
    assert_eq!(stale["code"], "PRODUCT_CONFLICT");
    assert_eq!(
        updated,
        json!({"version":updated["version"],"name":"Wild Sage","slug":"sage","id":created["id"]})
    );
    let events:Vec<(String,String)>=sqlx::query_as("SELECT action,request_id::text FROM audit_events WHERE product_id::text=$1 AND actor_id='20000000-0000-4000-8000-000000000001' ORDER BY action")
 .bind(created["id"].as_str().unwrap()).fetch_all(admin).await.unwrap();
    assert_eq!(
        events,
        vec![
            ("product.created".into(), first),
            ("product.updated".into(), second)
        ]
    );
    let invalid = sqlx::query("UPDATE products SET slug='bad slug' WHERE slug='sage'")
        .execute(admin)
        .await
        .unwrap_err();
    assert_eq!(
        invalid.as_database_error().unwrap().constraint(),
        Some("product_slug_syntax")
    );
    sqlx::query("ALTER TABLE audit_events ADD CONSTRAINT force_failure CHECK (false) NOT VALID")
        .execute(admin)
        .await
        .unwrap();
    assert_eq!(
        write(pool, "fixture-a", A, &item, json!({"name":"Rolled back"}))
            .await
            .0,
        500
    );
    assert_eq!(
        write(
            pool,
            "fixture-a",
            A,
            path,
            json!({"name":"Rolled back","slug":"rollback"})
        )
        .await
        .0,
        500
    );
    let names: Vec<String> = sqlx::query_scalar("SELECT name FROM products ORDER BY name")
        .fetch_all(admin)
        .await
        .unwrap();
    assert_eq!(names, ["Cedar Candle", "Sage", "Wild Sage"]);
}

#[sqlx::test]
async fn concurrent_product_edits_have_one_winner(admin: PgPool) {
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
        .max_connections(2)
        .connect_with(options)
        .await
        .unwrap();
    let (id, version): (uuid::Uuid, uuid::Uuid) =
        sqlx::query_as("SELECT id,version FROM products WHERE slug='cedar-candle'")
            .fetch_one(&admin)
            .await
            .unwrap();
    let path = format!("/v1/products/{id}");
    let edit = |price: i32| {
        write(
            &pool,
            "fixture-a",
            A,
            &path,
            json!({"expected_version":version,"unit_price_minor":price}),
        )
    };
    let (first, second) = tokio::join!(edit(1450), edit(1500));
    let mut results = [first, second];
    results.sort_by_key(|result| result.0);
    assert_eq!(results[0].0, 200);
    assert_eq!(results[1].0, 409);
    assert_eq!(results[1].1["code"], "PRODUCT_CONFLICT");
    let updates: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_events WHERE product_id=$1 AND action='product.updated'",
    )
    .bind(id)
    .fetch_one(&admin)
    .await
    .unwrap();
    assert_eq!(updates, 1);
}
