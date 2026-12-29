use super::*;
#[path = "failover.rs"]
mod failover;

#[sqlx::test(migrations = "./migrations")]
async fn public_sku(admin: PgPool) {
    let pool = setup(&admin).await;
    sqlx::raw_sql("UPDATE products SET unit_price_minor=2200,currency='USD' WHERE slug='birch-candle';
    INSERT INTO checkout_offers SELECT business_id,id,CASE WHEN slug='cedar-candle' THEN 1 ELSE 0 END,100,300,150 FROM products;
    INSERT INTO product_variants(business_id,product_id,sku,published) SELECT business_id,id,'CANDLE',true FROM products;").execute(&admin).await.unwrap();
    let router = create_router(AppState {
        pool,
        local_only: true,
    });
    for (store, name, price, stock) in [
        ("cedar", A.name, 1800, true),
        ("birch", B.name, 2200, false),
    ] {
        let response = router
            .clone()
            .oneshot(
                Request::get(format!("/v1/storefront/product?store={store}&sku=CANDLE"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), 200);
        println!(
            "{} request {}",
            store,
            response.headers()["x-request-id"].to_str().unwrap()
        );
        let body: Value =
            serde_json::from_slice(&to_bytes(response.into_body(), 4096).await.unwrap()).unwrap();
        assert_eq!(
            body,
            json!({"sku":"CANDLE","name":name,"unit_price_minor":price,"currency":"USD","in_stock":stock})
        );
    }
    if std::env::var_os("OEM_TEST_BROWSER").is_some() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let app = router.clone().route(
            "/",
            axum::routing::get(|| async {
                axum::response::Html(include_str!("../storefront/index.html"))
            }),
        );
        let task = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        let contract = tokio::process::Command::new("python3")
            .current_dir("../packages/contracts")
            .args([
                "-c",
                "import sys, check_live; check_live.check_storefront(int(sys.argv[1]))",
            ])
            .arg(addr.port().to_string())
            .status()
            .await
            .unwrap();
        assert!(contract.success());
        let status = tokio::process::Command::new("node")
            .arg("../apps/dashboard/tests/storefront.cjs")
            .arg(format!("http://{addr}"))
            .status()
            .await
            .unwrap();
        assert!(status.success());
        if let Some(starter) = std::env::var_os("OEM_STARTER") {
            sqlx::query("UPDATE product_variants SET sku='BIRCH' WHERE business_id=$1")
                .bind(B.business)
                .execute(&admin)
                .await
                .unwrap();
            let result = tokio::process::Command::new("node")
                .arg("../apps/dashboard/tests/two-stores.mjs")
                .arg(format!("http://{addr}"))
                .arg(starter)
                .status()
                .await
                .unwrap();
            assert!(result.success());
        }
        task.abort();
    }
    let snapshot = super::inventory::call(&router, A, A.business, A.product, None, 200).await;
    sqlx::raw_sql("
        INSERT INTO stripe_accounts(business_id,provider_account_id,request_id)
        SELECT business_id,'acct_Cedar',gen_random_uuid() FROM products WHERE slug='cedar-candle';
        INSERT INTO orders(id,business_id,actor_id,request_id,idempotency_key)
        SELECT gen_random_uuid(),business_id,user_id,gen_random_uuid(),gen_random_uuid()
        FROM memberships WHERE business_id='10000000-0000-4000-8000-000000000001';
        INSERT INTO checkout_orders(business_id,order_id,product_id,quantity,account,merchandise,discount,shipping,tax,rate,fee)
        SELECT business_id,o.id,p.id,1,'acct_Cedar',1800,0,0,0,0,0 FROM orders o JOIN products p USING(business_id) WHERE o.cart_review IS NULL;
    ").execute(&admin).await.unwrap();
    // A checkout reserved the last unit without changing the manual stock version.
    let stale = json!({"version":snapshot["version"],"available":1,"delta":-1});
    super::inventory::call(&router, A, A.business, A.product, Some(stale), 409).await;
    let held = json!({"version":snapshot["version"],"available":0,"delta":-1});
    super::inventory::call(&router, A, A.business, A.product, Some(held), 400).await;
    for (change, expected) in [
        ("SELECT 1",false),
        ("UPDATE checkout_orders SET released_at=now()",true),
        ("UPDATE checkout_orders SET released_at=NULL,paid_intent='pi_Cedar',event_id='evt_Cedar'",false),
        ("UPDATE checkout_orders SET restocked=1",true),
    ] {
        sqlx::query(change).execute(&admin).await.unwrap();
        let response=router.clone().oneshot(Request::get("/v1/storefront/product?store=cedar&sku=CANDLE").body(Body::empty()).unwrap()).await.unwrap();
        let body:Value=serde_json::from_slice(&to_bytes(response.into_body(),4096).await.unwrap()).unwrap();
        assert_eq!(body["in_stock"],expected);
    }
    sqlx::query("UPDATE product_variants SET published=false WHERE business_id=$1")
        .bind(A.business)
        .execute(&admin)
        .await
        .unwrap();
    for (query, status) in [
        ("store=cedar&sku=CANDLE", 404),
        ("store=unknown&sku=CANDLE", 404),
        ("store=birch&sku=OTHER", 404),
        ("store=cedar&sku=CANDLE&business_id=x", 400),
    ] {
        let response = router
            .clone()
            .oneshot(
                Request::get(format!("/v1/storefront/product?{query}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), status);
    }
}
