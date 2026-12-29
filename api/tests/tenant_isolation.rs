//! Disposable SQLx databases only. Exercise Axum and PostgreSQL independently.
use axum::{
    body::{to_bytes, Body},
    http::Request,
};
use platform_api::{app::create_router, state::AppState};
use serde_json::{json, Value};
use sqlx::{postgres::PgPoolOptions, PgPool};
use tower::ServiceExt;
use uuid::{uuid, Uuid};

#[derive(Clone, Copy)]
struct Store {
    business: Uuid,
    product: Uuid,
    subject: &'static str,
    token: &'static str,
    name: &'static str,
}
const A: Store = Store {
    business: uuid!("10000000-0000-4000-8000-000000000001"),
    product: uuid!("40000000-0000-4000-8000-000000000001"),
    subject: "owner-a",
    token: "fixture-a",
    name: "Cedar Candle",
};
const B: Store = Store {
    business: uuid!("10000000-0000-4000-8000-000000000002"),
    product: uuid!("40000000-0000-4000-8000-000000000002"),
    subject: "owner-b",
    token: "fixture-b",
    name: "Birch Candle",
};

async fn setup(admin: &PgPool) -> PgPool {
    // SQLx isolates databases, but CREATE ROLE is cluster-wide.
    static ROLE: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
    {
        let _guard = ROLE.lock().await;
        sqlx::raw_sql(include_str!("../local/runtime.sql"))
            .execute(admin)
            .await
            .unwrap();
    }
    sqlx::raw_sql(include_str!("../local/fixtures.sql"))
        .execute(admin)
        .await
        .unwrap();
    sqlx::query("INSERT INTO products (id,business_id,name,slug) VALUES ($1,$2,$3,'birch-candle')")
        .bind(B.product)
        .bind(B.business)
        .bind(B.name)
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
        .max_connections(1)
        .connect_with(options)
        .await
        .unwrap();
    assert!(platform_api::restricted(&pool).await.unwrap());
    pool
}

async fn unchanged(admin: &PgPool) {
    let rows: Vec<(Uuid, Uuid, String, String)> =
        sqlx::query_as("SELECT business_id,id,name,slug FROM products ORDER BY business_id")
            .fetch_all(admin)
            .await
            .unwrap();
    assert_eq!(
        rows,
        vec![
            (A.business, A.product, A.name.into(), "cedar-candle".into()),
            (B.business, B.product, B.name.into(), "birch-candle".into())
        ]
    );
    let events: i64 = sqlx::query_scalar("SELECT count(*) FROM audit_events")
        .fetch_one(admin)
        .await
        .unwrap();
    assert_eq!(events, 0);
}

async fn request(
    pool: &PgPool,
    actor: Store,
    scope: Store,
    method: &str,
    path: &str,
    body: Value,
    status: u16,
) -> Value {
    let app = create_router(AppState {
        pool: pool.clone(),
        local_only: true,
    });
    let req = Request::builder()
        .uri(path)
        .method(method)
        .header("authorization", format!("Bearer {}", actor.token))
        .header("x-business-id", scope.business.to_string())
        .header("content-type", "application/json")
        .body(if body.is_null() {
            Body::empty()
        } else {
            Body::from(body.to_string())
        })
        .unwrap();
    let res = app.oneshot(req).await.unwrap();
    assert_eq!(res.status(), status, "{method} {path} as {}", actor.subject);
    let bytes = to_bytes(res.into_body(), 4096).await.unwrap();
    let mut value: Value = serde_json::from_slice(&bytes).unwrap();
    if status >= 400 {
        Uuid::parse_str(value["request_id"].as_str().unwrap()).unwrap();
        value.as_object_mut().unwrap().remove("request_id");
        for store in [A, B] {
            let text = value.to_string();
            assert!(!text.contains(&store.business.to_string()));
            assert!(!text.contains(&store.product.to_string()));
            assert!(!text.contains(store.name));
        }
    }
    value
}

#[sqlx::test(migrations = "./migrations")]
async fn http_denies_foreign_business_and_hides_foreign_product(admin: PgPool) {
    let pool = setup(&admin).await;
    let path = "/v1/products";
    for (own, other) in [(A, B), (B, A)] {
        let item = format!("{path}/{}", other.product);
        let change = json!({"name":"Denied"});
        request(&pool, own, other, "GET", path, Value::Null, 403).await;
        request(
            &pool,
            own,
            other,
            "POST",
            path,
            json!({"name":"Denied","slug":"denied"}),
            403,
        )
        .await;
        request(&pool, own, other, "PATCH", &item, change.clone(), 403).await;
        let hidden = request(&pool, own, own, "PATCH", &item, change.clone(), 404).await;
        let missing = request(
            &pool,
            own,
            own,
            "PATCH",
            &format!("{path}/{}", Uuid::nil()),
            change,
            404,
        )
        .await;
        assert_eq!(hidden, missing);
        let visible = request(&pool, own, own, "GET", path, Value::Null, 200).await;
        assert_eq!(visible.as_array().unwrap().len(), 1);
        assert_eq!(visible[0]["id"], json!(own.product));
        assert_eq!(visible[0]["name"], own.name);
    }
    unchanged(&admin).await;
    pool.close().await;
}

const INSERT: &str =
    "INSERT INTO products (id,business_id,name,slug) VALUES (gen_random_uuid(),$1,'Test','test')";
const UPDATE: &str = "UPDATE products SET name='Test' WHERE id=$1";

async fn exercise_scope(
    pool: &PgPool,
    subject: &str,
    scope: &str,
    visible: Option<Uuid>,
    target: Store,
) {
    let mut tx = pool.begin().await.unwrap();
    sqlx::query("SELECT set_config('app.subject',$1,true),set_config('app.business_id',$2,true)")
        .bind(subject)
        .bind(scope)
        .execute(&mut *tx)
        .await
        .unwrap();
    // Deliberately omit the repository's business filter.
    let ids: Vec<Uuid> = sqlx::query_scalar("SELECT id FROM products")
        .fetch_all(&mut *tx)
        .await
        .unwrap();
    assert_eq!(ids, visible.into_iter().collect::<Vec<_>>());
    let affected = sqlx::query(UPDATE)
        .bind(target.product)
        .execute(&mut *tx)
        .await
        .unwrap()
        .rows_affected();
    assert_eq!(affected, 0);
    let err = sqlx::query(INSERT)
        .bind(target.business)
        .execute(&mut *tx)
        .await
        .unwrap_err();
    let db = err.as_database_error().unwrap();
    assert_eq!(db.code().as_deref(), Some("42501"));
    assert!(db.message().contains("row-level security policy"), "{db}");
    tx.rollback().await.unwrap();
}

#[sqlx::test(migrations = "./migrations")]
async fn postgres_enforces_membership_and_transaction_scope_without_api(admin: PgPool) {
    let pool = setup(&admin).await;
    let pid = "SELECT pg_backend_pid()";
    let backend: i32 = sqlx::query_scalar(pid).fetch_one(&pool).await.unwrap();
    for (own, other) in [(A, B), (B, A)] {
        let scope = own.business.to_string();
        // Positive controls rule out missing table privileges as a reason for denial.
        let mut tx = pool.begin().await.unwrap();
        sqlx::query(
            "SELECT set_config('app.subject',$1,true),set_config('app.business_id',$2,true)",
        )
        .bind(own.subject)
        .bind(&scope)
        .execute(&mut *tx)
        .await
        .unwrap();
        for (sql, id) in [(UPDATE, own.product), (INSERT, own.business)] {
            assert_eq!(
                sqlx::query(sql)
                    .bind(id)
                    .execute(&mut *tx)
                    .await
                    .unwrap()
                    .rows_affected(),
                1
            );
        }
        tx.rollback().await.unwrap();
        assert_clean(&pool, backend).await;
        exercise_scope(&pool, own.subject, &scope, Some(own.product), other).await;
        assert_clean(&pool, backend).await;
        exercise_scope(&pool, own.subject, &other.business.to_string(), None, other).await;
        exercise_scope(&pool, "", &scope, None, own).await;
        exercise_scope(&pool, own.subject, "", None, own).await;
    }

    // A second membership separates scope enforcement from membership enforcement.
    sqlx::query(
        "INSERT INTO memberships(id,user_id,business_id,role,status)
        SELECT gen_random_uuid(),id,$1,'owner','active' FROM users WHERE provider_subject=$2",
    )
    .bind(B.business)
    .bind(A.subject)
    .execute(&admin)
    .await
    .unwrap();
    for (own, other) in [(A, B), (B, A)] {
        exercise_scope(
            &pool,
            A.subject,
            &own.business.to_string(),
            Some(own.product),
            other,
        )
        .await;
    }
    let mut tx = pool.begin().await.unwrap();
    sqlx::query("SELECT set_config('app.subject',$1,true),set_config('app.business_id',$2,true)")
        .bind(A.subject)
        .bind(B.business.to_string())
        .execute(&mut *tx)
        .await
        .unwrap();
    tx.commit().await.unwrap();
    assert_clean(&pool, backend).await;
    unchanged(&admin).await;
    pool.close().await;
}

async fn assert_clean(pool: &PgPool, backend: i32) {
    let clean: (i32, bool, bool, i64) = sqlx::query_as(
        "SELECT pg_backend_pid(),
        nullif(current_setting('app.subject',true),'') IS NULL,
        nullif(current_setting('app.business_id',true),'') IS NULL,
        (SELECT count(*) FROM products)",
    )
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(clean, (backend, true, true, 0));
}

#[path = "tenant_isolation/permissions.rs"]
mod permissions;

#[sqlx::test(migrations = "./migrations")]
async fn reject_ambiguous_business_scope(admin: PgPool) {
    let pool = setup(&admin).await;
    for (first, second) in [(A, B), (B, A), (A, A)] {
        let app = create_router(AppState {
            pool: pool.clone(),
            local_only: true,
        });
        let req = Request::builder()
            .uri("/v1/products")
            .header("authorization", format!("Bearer {}", A.token))
            .header("x-business-id", first.business.to_string())
            .header("x-business-id", second.business.to_string())
            .body(Body::empty())
            .unwrap();
        assert_eq!(app.oneshot(req).await.unwrap().status(), 400);
    }
}
#[path = "tenant_isolation/storefront.rs"]
mod storefront;

#[path = "tenant_isolation/inventory.rs"]
mod inventory;

#[path = "tenant_isolation/cart.rs"]
mod cart;

#[path = "tenant_isolation/provision.rs"]
mod provision;
