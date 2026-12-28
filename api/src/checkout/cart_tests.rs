use super::{quote, repo};
use crate::{
    app::create_router,
    state::AppState,
    tenancy::{Context, Identity},
};
use axum::{
    body::{to_bytes, Body},
    http::Request,
};
use serde_json::{json, Value};
use sqlx::{postgres::PgPoolOptions, PgPool};
use tower::ServiceExt;
use uuid::{uuid, Uuid};

pub(super) async fn fixture(admin: &PgPool) -> PgPool {
    sqlx::raw_sql(include_str!("../../local/runtime.sql"))
        .execute(admin)
        .await
        .unwrap();
    sqlx::raw_sql(include_str!("../../local/fixtures.sql"))
        .execute(admin)
        .await
        .unwrap();
    sqlx::raw_sql(
        "
        INSERT INTO pricing_access(business_id,commerce) SELECT business_id,true FROM products;
        INSERT INTO pricing_events(business_id,revision,actor_id,side,action,plan,request_id)
            SELECT business_id,1,user_id,'owner','accept','sales',gen_random_uuid()
            FROM memberships WHERE business_id IN (SELECT business_id FROM products);
        INSERT INTO trial_events(business_id,revision,request_id,ends_at)
            SELECT business_id,1,gen_random_uuid(),now()+interval '1 day' FROM products;
        INSERT INTO checkout_offers (business_id,product_id,stock,discount,shipping,tax)
            SELECT business_id,id,2,100,300,150 FROM products;
        INSERT INTO product_variants(business_id,product_id,sku,published)
            SELECT business_id,id,'CANDLE',true FROM products;
    ",
    )
    .execute(admin)
    .await
    .unwrap();
    let options = admin
        .connect_options()
        .as_ref()
        .clone()
        .username("platform_runtime")
        .password("local_runtime_only");
    PgPoolOptions::new()
        .max_connections(2)
        .connect_with(options)
        .await
        .unwrap()
}

pub(super) async fn draft(pool: &PgPool, quantity: i32) -> Uuid {
    let router = create_router(AppState {
        pool: pool.clone(),
        local_only: true,
    });
    let approved = json!({"store":"cedar","sku":"CANDLE","quantity":quantity,"name":"Cedar Candle","currency":"USD",
        "unit_price_minor":1800,"subtotal":1800*quantity,"discount":100,"shipping":300,"tax":150,"total":1800*quantity+350});
    let response = router
        .oneshot(
            Request::post("/v1/cart/drafts")
                .header("content-type", "application/json")
                .header("idempotency-key", Uuid::new_v4().to_string())
                .body(Body::from(approved.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), 201);
    let draft: Value =
        serde_json::from_slice(&to_bytes(response.into_body(), 4096).await.unwrap()).unwrap();
    draft["order_id"].as_str().unwrap().parse().unwrap()
}

pub(super) fn owner() -> Context {
    let request_id = Uuid::new_v4();
    Context {
        business: uuid!("10000000-0000-4000-8000-000000000001"),
        request_id,
        subject: Identity {
            uid: "owner-a".into(),
            provider: "local",
            email: None,
            email_verified: false,
            request_id,
        },
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn guest_snapshot_reaches_checkout_under_owner_rls(admin: PgPool) {
    let pool = fixture(&admin).await;
    let id = draft(&pool, 2).await;
    let mut c = owner();
    for (change,expected) in [
        ("SELECT 1",true),
        ("UPDATE checkout_offers SET tax=151,shipping=299",false),
        ("UPDATE checkout_offers SET tax=150,shipping=300;UPDATE product_variants SET published=false",false),
        ("UPDATE product_variants SET published=true;UPDATE products SET unit_price_minor=1801",false),
        ("UPDATE products SET unit_price_minor=1800;UPDATE checkout_offers SET stock=1",false),
    ]{
        sqlx::raw_sql(change).execute(&admin).await.unwrap();
        let mut tx=repo::owner(&pool,&c).await.unwrap().unwrap();
        let result=repo::item(&mut tx,c.business,id).await.unwrap().and_then(|item|quote(&item,id,"acct_demo".into()).ok());
        assert_eq!(result.map(|q|q.total()),expected.then_some(3950));
        tx.rollback().await.unwrap();
    }
    c.business = uuid!("10000000-0000-4000-8000-000000000002");
    c.subject.uid = "owner-b".into();
    let mut tx = repo::owner(&pool, &c).await.unwrap().unwrap();
    assert!(repo::item(&mut tx, c.business, id).await.unwrap().is_none());
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM orders")
            .fetch_one(&mut *tx)
            .await
            .unwrap(),
        0
    );
}
