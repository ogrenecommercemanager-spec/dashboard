use super::Payment;
use crate::{
    app::create_router,
    fulfillment::service,
    state::AppState,
    tenancy::{Context, Identity},
};
use axum::response::IntoResponse;
use serde_json::{json, Value};
use sqlx::{postgres::PgPoolOptions, PgPool};
use uuid::{uuid, Uuid};

const BUSINESS: Uuid = uuid!("10000000-0000-4000-8000-000000000001");

fn employee() -> Context {
    let request_id = Uuid::new_v4();
    Context {
        business: BUSINESS,
        request_id,
        subject: Identity {
            provider: "firebase-emulator",
            uid: "packer".into(),
            email: None,
            email_verified: false,
            request_id,
        },
    }
}

async fn submit(
    pool: &PgPool,
    id: Uuid,
    status: &str,
    quantity: i32,
    tracking: &str,
    expected: u16,
) {
    let c = employee();
    let request = c.request_id;
    let input = service::Change {
        status: status.into(),
        quantity,
        tracking: tracking.into(),
    };
    match service::run(pool, c, id, Some(input)).await {
        Ok(result) => {
            assert_eq!(expected, 200);
            let value = serde_json::to_value(result).unwrap();
            assert_eq!(value["status"], status);
            assert_eq!(value["tracking"], tracking);
            println!("fulfillment {status} {request}");
        }
        Err(e) => assert_eq!(e.into_response().status(), expected, "{status}"),
    }
}

async fn payment(pool: &PgPool, order: Uuid, amount: i32, refunds: &[(String, i32)]) {
    let intent = format!("pi_{}", order.simple());
    let s: Value = json!({"object":"checkout.session","livemode":false,"mode":"payment","currency":"usd",
        "customer_details":{"email":"buyer@example.test"},"amount_total":amount,"client_reference_id":order.to_string(),"status":"complete","payment_status":"paid",
        "payment_intent":intent,"id":format!("cs_test_{}",order.simple())});
    let payment = Payment {
        account: "acct_Fixture",
        order,
        intent: &intent,
        event: &format!("evt_{}", Uuid::new_v4().simple()),
    };
    assert!(payment.record(pool, &s, refunds).await.is_ok());
}

#[sqlx::test(migrations = "./migrations")]
async fn paid_handoff(admin: PgPool) {
    sqlx::raw_sql(include_str!("../../local/runtime.sql"))
        .execute(&admin)
        .await
        .unwrap();
    sqlx::raw_sql(include_str!("../../local/fixtures.sql"))
        .execute(&admin)
        .await
        .unwrap();
    sqlx::raw_sql("
        INSERT INTO users(id,auth_provider,provider_subject) VALUES(gen_random_uuid(),'firebase-emulator','packer');
        INSERT INTO memberships(id,user_id,business_id,role,status)
          SELECT gen_random_uuid(),id,'10000000-0000-4000-8000-000000000001','employee','active' FROM users WHERE provider_subject='packer';
        INSERT INTO stripe_accounts(business_id,provider_account_id,request_id)
          SELECT business_id,'acct_Fixture',gen_random_uuid() FROM products;
        INSERT INTO checkout_offers(business_id,product_id,stock,discount,shipping,tax)
          SELECT business_id,id,50,0,0,0 FROM products;
        INSERT INTO orders(id,business_id,actor_id,request_id,idempotency_key)
          SELECT gen_random_uuid(),business_id,user_id,gen_random_uuid(),gen_random_uuid() FROM memberships,generate_series(1,9)
          WHERE role='owner' AND business_id='10000000-0000-4000-8000-000000000001';
        INSERT INTO order_items(business_id,order_id,product_id,name,slug,quantity,unit_price_minor,currency)
          SELECT business_id,o.id,p.id,p.name,p.slug,2,1800,'USD' FROM orders o JOIN products p USING(business_id);
        INSERT INTO checkout_orders(business_id,order_id,product_id,quantity,account,merchandise,discount,shipping,tax,rate,fee,session_id)
          SELECT business_id,order_id,product_id,2,'acct_Fixture',3600,0,0,0,0,0,'cs_test_'||replace(order_id::text,'-','') FROM order_items;
    ").execute(&admin).await.unwrap();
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
    let ids: Vec<Uuid> = sqlx::query_scalar("SELECT id FROM orders ORDER BY id")
        .fetch_all(&admin)
        .await
        .unwrap();
    let ship = "shipped";
    let ready = "ready_for_pickup";
    let pickup = "picked_up";
    payment(&pool, ids[0], 3599, &[]).await;
    submit(&pool, ids[0], ship, 2, "TRACK", 409).await;
    for &id in &ids[1..] {
        payment(&pool, id, 3600, &[]).await;
    }
    payment(&pool, ids[1], 3600, &[("re_full".into(), 3600)]).await;
    submit(&pool, ids[1], ready, 2, "", 409).await;
    sqlx::query(
        "INSERT INTO fulfillment_work(business_id,order_id,canceled_at) VALUES($1,$2,now())",
    )
    .bind(BUSINESS)
    .bind(ids[2])
    .execute(&admin)
    .await
    .unwrap();
    submit(&pool, ids[2], ship, 2, "TRACK", 409).await;
    submit(&pool, ids[3], pickup, 2, "", 409).await;
    submit(&pool, ids[3], ready, 2, "", 200).await;
    submit(&pool, ids[3], ship, 2, "TRACK", 409).await;
    submit(&pool, ids[3], pickup, 2, "", 200).await;
    submit(&pool, ids[3], pickup, 2, "", 200).await;
    submit(&pool, ids[4], ship, 2, "", 400).await;
    payment(&pool, ids[4], 3600, &[("re_partial".into(), 1800)]).await;
    sqlx::query("UPDATE checkout_orders SET restocked=1 WHERE order_id=$1")
        .bind(ids[4])
        .execute(&admin)
        .await
        .unwrap();
    submit(&pool, ids[4], ship, 2, "TRACK", 409).await;
    tokio::join!(
        submit(&pool, ids[4], ship, 1, "TRACK", 200),
        submit(&pool, ids[4], ship, 1, "TRACK", 200)
    );
    submit(&pool, ids[4], ship, 1, "OTHER", 409).await;
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM fulfillments")
            .fetch_one(&admin)
            .await
            .unwrap(),
        3
    );
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM checkout_orders WHERE shipped")
            .fetch_one(&admin)
            .await
            .unwrap(),
        2
    );
    sqlx::query(
        "INSERT INTO refund_requests(business_id,order_id,prior,amount,actor_id,fee_credit)
        SELECT business_id,id,0,100,actor_id,0 FROM orders WHERE id=$1",
    )
    .bind(ids[5])
    .execute(&admin)
    .await
    .unwrap();
    submit(&pool, ids[5], ship, 2, "TRACK", 409).await;
    submit(&pool, ids[8], ready, 2, "", 200).await;
    sqlx::query("UPDATE memberships SET status='revoked' WHERE role='employee'")
        .execute(&admin)
        .await
        .unwrap();
    submit(&pool, ids[6], ship, 2, "TRACK", 403).await;
    crate::notifications::tests::exercise(&admin, &pool, BUSINESS).await;
    if std::env::var_os("OEM_TEST_BROWSER").is_some() {
        let mobile = std::env::var_os("OEM_IOS_DEVICE").is_some();
        let order = if mobile {
            Some(mobile_order(&admin, &pool).await)
        } else {
            None
        };
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let router = create_router(AppState {
            pool,
            local_only: true,
        });
        let router =
            if let Some(id) = order.filter(|_| std::env::var_os("OEM_LOSE_SHIPMENT").is_some()) {
                use axum::{
                    extract::Request,
                    middleware::{self, Next},
                };
                let lost = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
                router.layer(middleware::from_fn(move |req: Request, next: Next| {
                    let lost = lost.clone();
                    async move {
                        let target = req.method() == "POST"
                            && req
                                .uri()
                                .path()
                                .eq_ignore_ascii_case(&format!("/v1/orders/{id}/fulfillment"));
                        let result = next.run(req).await;
                        if target
                            && result.status().is_success()
                            && !lost.swap(true, std::sync::atomic::Ordering::SeqCst)
                        {
                            return axum::http::StatusCode::BAD_GATEWAY.into_response();
                        }
                        result
                    }
                }))
            } else {
                router
            };
        let task = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
        let result = tokio::process::Command::new("node")
            .arg("../apps/dashboard/tests/fulfillment.cjs")
            .arg(format!("http://{addr}"))
            .args(ids.iter().map(Uuid::to_string))
            .args(order.map(|id| id.to_string()))
            .status()
            .await
            .unwrap();
        task.abort();
        assert!(result.success());
        if let Some(id) = order {
            verify_mobile_shipment(&admin, id).await;
        }
    }
}

// Add a paid order after the notification suite has checked its exact event totals.
async fn mobile_order(admin: &PgPool, pool: &PgPool) -> Uuid {
    let order = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO orders(id,business_id,actor_id,request_id,idempotency_key)
        SELECT $1,business_id,user_id,gen_random_uuid(),gen_random_uuid()
        FROM memberships WHERE business_id=$2 AND role='owner' AND status='active'",
    )
    .bind(order)
    .bind(BUSINESS)
    .execute(admin)
    .await
    .unwrap();
    sqlx::query("INSERT INTO order_items(business_id,order_id,product_id,name,slug,quantity,unit_price_minor,currency)
        SELECT business_id,$1,id,name,slug,2,unit_price_minor,currency FROM products
        WHERE business_id=$2 AND slug='cedar-candle'")
        .bind(order).bind(BUSINESS).execute(admin).await.unwrap();
    sqlx::query("INSERT INTO checkout_orders(business_id,order_id,product_id,quantity,account,merchandise,discount,shipping,tax,rate,fee,session_id)
        SELECT business_id,order_id,product_id,quantity,'acct_Fixture',quantity*unit_price_minor,0,0,0,0,0,'cs_test_'||replace(order_id::text,'-','')
        FROM order_items WHERE order_id=$1")
        .bind(order).execute(admin).await.unwrap();
    submit(pool, order, "shipped", 2, "REVOKED", 403).await;
    payment(pool, order, 3600, &[]).await;
    let captures: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM checkout_orders c
        JOIN payment_ledger l USING(business_id,order_id)
        WHERE c.business_id=$1 AND c.order_id=$2 AND c.shipped IS FALSE
        AND l.action='capture' AND l.provider_id=c.paid_intent AND l.scope=c.account
        AND l.amount_minor=3600 AND l.amount_minor=c.merchandise+c.shipping+c.tax",
    )
    .bind(BUSINESS)
    .bind(order)
    .fetch_one(admin)
    .await
    .unwrap();
    assert_eq!(captures, 1);
    submit(pool, order, "shipped", 2, "REVOKED", 403).await;
    order
}

async fn verify_mobile_shipment(admin: &PgPool, order: Uuid) {
    let rows: Vec<(Uuid, Uuid, Uuid, String, i32, String, bool)> = sqlx::query_as(
        "SELECT f.business_id,f.actor_id,f.request_id,f.status,f.quantity,f.tracking,c.shipped
        FROM fulfillments f JOIN checkout_orders c USING(business_id,order_id)
        WHERE f.order_id=$1",
    )
    .bind(order)
    .fetch_all(admin)
    .await
    .unwrap();
    assert_eq!(rows.len(), 1);
    let request = rows[0].2;
    assert_eq!(
        rows[0],
        (
            BUSINESS,
            uuid!("20000000-0000-4000-8000-000000000001"),
            request,
            "shipped".into(),
            2,
            "MOBILE-083".into(),
            true
        )
    );
    println!("Mobile shipment order={order} request={request} capture=3600 events=1");
}
