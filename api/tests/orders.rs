use axum::{
    body::{to_bytes, Body},
    http::Request,
};
use platform_api::{app::create_router, state::AppState};
use serde_json::{json, Value};
use sqlx::{postgres::PgPoolOptions, PgPool};
use tower::ServiceExt;
use uuid::Uuid;

const A: &str = "10000000-0000-4000-8000-000000000001";
const B: &str = "10000000-0000-4000-8000-000000000002";
const CEDAR: &str = "40000000-0000-4000-8000-000000000001";
const SAGE: &str = "40000000-0000-4000-8000-000000000002";
const BIRCH: &str = "40000000-0000-4000-8000-000000000003";

async fn post(pool: &PgPool, actor: &str, business: &str, key: &str, body: &Value) -> (u16, Value) {
    let app = create_router(AppState {
        pool: pool.clone(),
        local_only: true,
    });
    let mut req = Request::post("/v1/orders")
        .header("content-type", "application/json")
        .header("authorization", format!("Bearer fixture-{actor}"))
        .header("x-business-id", business);
    if !key.is_empty() {
        req = req.header("idempotency-key", key);
    }
    let response = app
        .oneshot(req.body(Body::from(body.to_string())).unwrap())
        .await
        .unwrap();
    let status = response.status().as_u16();
    let bytes = to_bytes(response.into_body(), 8192).await.unwrap();
    (status, serde_json::from_slice(&bytes).unwrap())
}

async fn counts(admin: &PgPool) -> (i64, i64, i64) {
    sqlx::query_as(
        "SELECT (SELECT count(*) FROM orders),(SELECT count(*) FROM order_items),
       (SELECT count(*) FROM outbox_events WHERE event_type='order.created')",
    )
    .fetch_one(admin)
    .await
    .unwrap()
}

#[path = "orders/properties.rs"]
mod properties;

async fn setup(admin: &PgPool) -> PgPool {
    // SQLx creates a database per test, but the login is cluster-wide.
    static ROLE: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
    let guard = ROLE.lock().await;
    sqlx::raw_sql(include_str!("../local/runtime.sql"))
        .execute(admin)
        .await
        .unwrap();
    drop(guard);
    sqlx::raw_sql(include_str!("../local/fixtures.sql"))
        .execute(admin)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO products(id,business_id,name,slug,unit_price_minor,currency)
        VALUES ($1,$2,'Sage','sage',1200,'USD'),($3,$4,'Birch','birch',500,'USD')",
    )
    .bind(SAGE.parse::<Uuid>().unwrap())
    .bind(A.parse::<Uuid>().unwrap())
    .bind(BIRCH.parse::<Uuid>().unwrap())
    .bind(B.parse::<Uuid>().unwrap())
    .execute(admin)
    .await
    .unwrap();
    let options = admin
        .connect_options()
        .as_ref()
        .clone()
        .username("platform_runtime")
        .password("local_runtime_only");
    let pool = PgPoolOptions::new()
        .max_connections(4)
        .connect_with(options)
        .await
        .unwrap();
    assert!(platform_api::restricted(&pool).await.unwrap());
    pool
}

#[sqlx::test(migrations = "./migrations")]
async fn draft_is_atomic_immutable_and_retry_safe(admin: PgPool) {
    let pool = setup(&admin).await;
    let key = Uuid::new_v4().to_string();
    let cedar = json!({"product_id":CEDAR,"quantity":2});
    let sage = json!({"product_id":SAGE,"quantity":1});
    let birch = json!({"product_id":BIRCH,"quantity":1});
    let body = json!({"items":[cedar,sage]});
    for invalid in [
        json!([]),
        json!([cedar, cedar]),
        json!([{"product_id":CEDAR,"quantity":0}]),
        json!([{"product_id":CEDAR,"quantity":1,"unit_price_minor":1}]),
    ] {
        assert_eq!(
            post(&pool, "a", A, &key, &json!({"items":invalid})).await.0,
            400
        );
    }
    assert_eq!(post(&pool, "a", A, "", &body).await.0, 400);
    assert_eq!(post(&pool, "b", A, &key, &body).await.0, 403);
    assert_eq!(
        post(&pool, "a", A, &key, &json!({"items":[cedar,birch]}))
            .await
            .0,
        404
    );
    assert_eq!(counts(&admin).await, (0, 0, 0));

    let unpriced:Uuid=sqlx::query_scalar("INSERT INTO products(id,business_id,name,slug)
        SELECT gen_random_uuid(),business_id,'Tea','tea' FROM products WHERE slug='sage' RETURNING id")
        .fetch_one(&admin).await.unwrap();
    let partial = json!({"items":[cedar,{"product_id":unpriced,"quantity":1}]});
    assert_eq!(post(&pool, "a", A, &key, &partial).await.0, 404);
    sqlx::query("UPDATE products SET unit_price_minor=500,currency='EUR' WHERE slug='tea'")
        .execute(&admin)
        .await
        .unwrap();
    assert_eq!(post(&pool, "a", A, &key, &partial).await.0, 400);
    assert_eq!(counts(&admin).await, (0, 0, 0));

    sqlx::query("ALTER TABLE outbox_events ADD CONSTRAINT fail_last_step CHECK (false)")
        .execute(&admin)
        .await
        .unwrap();
    assert_eq!(post(&pool, "a", A, &key, &body).await.0, 500);
    assert_eq!(counts(&admin).await, (0, 0, 0));
    sqlx::query("ALTER TABLE outbox_events DROP CONSTRAINT fail_last_step")
        .execute(&admin)
        .await
        .unwrap();

    let (first, second) = tokio::join!(
        post(&pool, "a", A, &key, &body),
        post(&pool, "a", A, &key, &body)
    );
    assert_eq!(first.0, 201, "{}", first.1);
    assert_eq!(first, second);
    assert_eq!(counts(&admin).await, (1, 2, 1));
    assert_eq!(
        first.1["items"][0],
        json!({"product_id":CEDAR,"quantity":2,"name":"Cedar Candle","slug":"cedar-candle","unit_price_minor":1800,"currency":"USD"})
    );
    sqlx::query(
        "UPDATE products SET name='Renamed',unit_price_minor=2300 WHERE slug='cedar-candle'",
    )
    .execute(&admin)
    .await
    .unwrap();
    let reverse = json!({"items":[sage,cedar]});
    assert_eq!(post(&pool, "a", A, &key, &reverse).await, first);
    assert_eq!(
        post(&pool, "a", A, &key, &json!({"items":[sage]})).await.0,
        409
    );
    assert_eq!(counts(&admin).await, (1, 2, 1));

    for statement in [
        "UPDATE order_items SET quantity=42",
        "DELETE FROM order_items",
        "INSERT INTO order_items(business_id,order_id,product_id,name,slug,quantity,unit_price_minor,currency)
         SELECT o.business_id,o.id,p.id,p.name,p.slug,1,p.unit_price_minor,p.currency
         FROM orders o JOIN products p ON p.business_id=o.business_id WHERE p.slug='tea'",
    ] {
        let mut tx = pool.begin().await.unwrap();
        platform_context(&mut tx, "owner-a", A).await;
        let err = sqlx::query(statement).execute(&mut *tx).await.unwrap_err();
        assert_eq!(
            err.as_database_error().unwrap().code().as_deref(),
            Some("42501")
        );
        tx.rollback().await.unwrap();
    }
    let mut tx = pool.begin().await.unwrap();
    platform_context(&mut tx, "owner-b", B).await;
    for table in ["orders", "order_items", "outbox_events"] {
        let count: i64 = sqlx::query_scalar(&format!("SELECT count(*) FROM {table}"))
            .fetch_one(&mut *tx)
            .await
            .unwrap();
        assert_eq!(count, 0);
    }
    tx.rollback().await.unwrap();
    let other = post(&pool, "b", B, &key, &json!({"items":[birch]})).await;
    assert_eq!(other.0, 201);
    assert_ne!(first.1["id"], other.1["id"]);
    assert_eq!(counts(&admin).await, (2, 3, 2));
    sqlx::query("UPDATE memberships SET status='revoked'")
        .execute(&admin)
        .await
        .unwrap();
    assert_eq!(post(&pool, "a", A, &key, &body).await.0, 403);
    pool.close().await;
}

async fn platform_context(db: &mut sqlx::PgConnection, subject: &str, business: &str) {
    sqlx::query("SELECT set_config('app.subject',$1,true),set_config('app.business_id',$2,true)")
        .bind(subject)
        .bind(business)
        .execute(db)
        .await
        .unwrap();
}
