use super::*;

async fn send(app: &axum::Router, input: Value, key: Option<Uuid>, expected: u16) -> Value {
    let mut req = Request::post(if key.is_some() {
        "/v1/cart/drafts"
    } else {
        "/v1/cart"
    })
    .header("content-type", "application/json");
    if let Some(key) = key {
        req = req.header("idempotency-key", key.to_string());
    }
    let res = app
        .clone()
        .oneshot(req.body(Body::from(input.to_string())).unwrap())
        .await
        .unwrap();
    let status = res.status();
    let rid = res.headers()["x-request-id"].to_str().unwrap().to_owned();
    let body: Value =
        serde_json::from_slice(&to_bytes(res.into_body(), 4096).await.unwrap()).unwrap();
    assert_eq!(status, expected, "{body}");
    if expected == 201 {
        println!("cart request {}", rid);
    }
    body
}

#[sqlx::test(migrations = "./migrations")]
async fn cart_confirmation(admin: PgPool) {
    let runtime = setup(&admin).await;
    let pool = PgPoolOptions::new()
        .max_connections(2)
        .min_connections(2)
        .connect_with(runtime.connect_options().as_ref().clone())
        .await
        .unwrap();
    sqlx::raw_sql(
        "INSERT INTO checkout_offers(business_id,product_id,stock,discount,shipping,tax)
        SELECT business_id,id,2,100,300,150 FROM products WHERE slug='cedar-candle';
        INSERT INTO product_variants(business_id,product_id,sku,published)
        SELECT business_id,id,'CANDLE',true FROM products WHERE slug='cedar-candle';",
    )
    .execute(&admin)
    .await
    .unwrap();
    let app = create_router(AppState {
        pool: pool.clone(),
        local_only: true,
    });
    let item = json!({"store":"cedar","sku":"CANDLE","quantity":2});
    let quote = send(&app, item.clone(), None, 200).await;
    assert_eq!(
        quote,
        json!({"store":"cedar","sku":"CANDLE","quantity":2,"name":"Cedar Candle","unit_price_minor":1800,"currency":"USD","subtotal":3600,"discount":100,"shipping":300,"tax":150,"total":3950})
    );
    let key = Some(Uuid::new_v4());
    for field in [
        "unit_price_minor",
        "subtotal",
        "discount",
        "shipping",
        "tax",
        "total",
        "quantity",
        "currency",
    ] {
        let mut bad = quote.clone();
        bad[field] = if field == "currency" {
            json!("EUR")
        } else {
            json!(bad[field].as_i64().unwrap() - 1)
        };
        assert_eq!(send(&app, bad, key, 409).await["code"], "PRICE_CHANGED");
    }
    let mut equal = quote.clone();
    equal["tax"] = json!(149);
    equal["shipping"] = json!(301);
    send(&app, equal, key, 409).await;
    let mut foreign = quote.clone();
    foreign["store"] = json!("birch");
    send(&app, foreign, key, 404).await;
    for (sql,expected) in [
      ("UPDATE product_variants SET published=false",404),
      ("UPDATE product_variants SET published=true;UPDATE checkout_offers SET stock=1",409),
      ("UPDATE checkout_offers SET stock=2,tax=151",409),
      ("UPDATE checkout_offers SET tax=150;UPDATE products SET unit_price_minor=1801 WHERE slug='cedar-candle'",409),
    ]{
        sqlx::raw_sql(sql).execute(&admin).await.unwrap();
        send(&app,quote.clone(),key,expected).await;
    }
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM orders")
            .fetch_one(&admin)
            .await
            .unwrap(),
        0
    );
    let corrected = send(&app, item.clone(), None, 200).await;
    assert_eq!(corrected["total"], 3952);
    let (one, two) = tokio::join!(
        send(&app, corrected.clone(), key, 201),
        send(&app, corrected.clone(), key, 201)
    );
    assert_eq!(one, two);
    sqlx::query("UPDATE product_variants SET published=false")
        .execute(&admin)
        .await
        .unwrap();
    assert_eq!(send(&app, corrected, key, 201).await, one);
    assert_eq!(
        send(&app, quote, key, 409).await["code"],
        "IDEMPOTENCY_CONFLICT"
    );
    let counts:(i64,i64,i64,i64,i32)=sqlx::query_as("SELECT (SELECT count(*) FROM orders),(SELECT count(*) FROM order_items),(SELECT count(*) FROM outbox_events),(SELECT count(*) FROM checkout_orders),(SELECT unit_price_minor FROM order_items)").fetch_one(&admin).await.unwrap();
    assert_eq!(counts, (1, 1, 1, 0, 1801));
    let hidden: i64 = sqlx::query_scalar("SELECT count(*) FROM orders")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(hidden, 0);
}
