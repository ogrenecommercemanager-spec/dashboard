use super::*;

pub(super) async fn call(
    router: &axum::Router,
    store: Store,
    business: Uuid,
    id: Uuid,
    input: Option<Value>,
    status: u16,
) -> Value {
    let path = format!("/v1/products/{id}/inventory");
    let request = if input.is_some() {
        Request::patch(path)
    } else {
        Request::get(path)
    };
    let response = router
        .clone()
        .oneshot(
            request
                .header("Authorization", format!("Bearer {}", store.token))
                .header("X-Business-Id", business.to_string())
                .header("Content-Type", "application/json")
                .body(Body::from(input.map(|v| v.to_string()).unwrap_or_default()))
                .unwrap(),
        )
        .await
        .unwrap();
    let actual = response.status();
    let rid = response.headers()["x-request-id"]
        .to_str()
        .unwrap()
        .to_owned();
    let mut value: Value =
        serde_json::from_slice(&to_bytes(response.into_body(), 4096).await.unwrap()).unwrap();
    assert_eq!(actual, status, "{value}");
    if status == 200 {
        value["request_id"] = json!(rid);
    }
    value
}

#[sqlx::test(migrations = "./migrations")]
async fn stock_edits(admin: PgPool) {
    let pool = setup(&admin).await;
    sqlx::raw_sql(
        "INSERT INTO checkout_offers(business_id,product_id,stock,discount,shipping,tax)
        SELECT business_id,id,2,0,0,0 FROM products",
    )
    .execute(&admin)
    .await
    .unwrap();
    let router = create_router(AppState {
        pool: pool.clone(),
        local_only: true,
    });
    let snapshot = call(&router, A, A.business, A.product, None, 200).await;
    let change = json!({"version":snapshot["version"],"available":2,"delta":-2});
    for (store, business, product, status) in [
        (B, A.business, A.product, 403),
        (B, B.business, A.product, 404),
        (A, A.business, B.product, 404),
    ] {
        call(
            &router,
            store,
            business,
            product,
            Some(change.clone()),
            status,
        )
        .await;
    }
    for delta in [0, -3, i32::MAX] {
        let mut bad = change.clone();
        bad["delta"] = json!(delta);
        call(&router, A, A.business, A.product, Some(bad), 400).await;
    }
    let saved = call(&router, A, A.business, A.product, Some(change.clone()), 200).await;
    assert_eq!(saved["available"], 0);
    assert_ne!(snapshot["version"], saved["version"]);
    call(&router, A, A.business, A.product, Some(change), 409).await;
    let row:(Uuid,Uuid,Uuid,i32,i32,Uuid,Uuid)=sqlx::query_as("SELECT business_id,product_id,actor_id,before_stock,after_stock,request_id,version FROM inventory_movements").fetch_one(&admin).await.unwrap();
    assert_eq!(
        row,
        (
            A.business,
            A.product,
            uuid!("20000000-0000-4000-8000-000000000001"),
            2,
            0,
            saved["request_id"].as_str().unwrap().parse().unwrap(),
            saved["version"].as_str().unwrap().parse().unwrap()
        )
    );
    println!("adjustment {}", row.5);
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM inventory_movements")
            .fetch_one(&admin)
            .await
            .unwrap(),
        1
    );
    for sql in [
        "DELETE FROM inventory_movements",
        "UPDATE inventory_movements SET after_stock=1",
    ] {
        assert_eq!(
            sqlx::query(sql)
                .execute(&pool)
                .await
                .unwrap_err()
                .as_database_error()
                .unwrap()
                .code()
                .unwrap(),
            "42501"
        );
    }
    assert_eq!(
        call(&router, B, B.business, B.product, None, 200).await["available"],
        2
    );

    // Test RLS independently of the Rust query predicates and handler checks.
    for store in [A, B] {
        let mut tx = pool.begin().await.unwrap();
        sqlx::query("SELECT set_config('app.subject',$1,true),set_config('app.provider','local',true),
            set_config('app.business_id',$2,true),set_config('app.stock_request',gen_random_uuid()::text,true)")
            .bind(store.subject).bind(store.business.to_string()).execute(&mut *tx).await.unwrap();
        let visible: i64 = sqlx::query_scalar("SELECT count(*) FROM inventory_movements")
            .fetch_one(&mut *tx)
            .await
            .unwrap();
        assert_eq!(visible, i64::from(store.business == A.business));
        let other = if store.business == A.business { B } else { A };
        assert_eq!(
            sqlx::query("UPDATE checkout_offers SET stock=9 WHERE product_id=$1")
                .bind(other.product)
                .execute(&mut *tx)
                .await
                .unwrap()
                .rows_affected(),
            0
        );
        let forged=sqlx::query("INSERT INTO inventory_movements(business_id,product_id,actor_id,request_id,before_stock,after_stock,version)
             VALUES ($1,$2,pricing_actor(),current_setting('app.stock_request')::uuid,1,9,gen_random_uuid())")
             .bind(store.business).bind(store.product).execute(&mut *tx).await.unwrap_err();
        assert_eq!(forged.as_database_error().unwrap().code().unwrap(), "42501");
        tx.rollback().await.unwrap();
    }
}
