// Exercise the real reservation, payment replay and reconciliation paths.
// Only the provider responses and passage of time are simulated.
use super::{
    cart_tests::{draft, fixture, owner},
    start_with, Sessions,
};
use crate::{
    app::create_router,
    checkout::{reconcile, replay, Input},
    state::AppState,
};
use axum::{
    body::{to_bytes, Body},
    http::Request,
    response::IntoResponse,
};
use serde_json::{json, Value};
use sqlx::PgPool;
use std::sync::Mutex;
use tower::ServiceExt;
use uuid::Uuid;

const ACCOUNT: &str = "acct_Race";

#[derive(Clone, Copy, PartialEq, Default)]
enum Mode {
    #[default]
    Open,
    LostCreation,
    LostLookup,
    ExpireUnconfirmed,
    ExpireConfirmed,
    CompletionWins,
    Paid,
    Expired,
    ExpiredPaid,
    WrongSession,
    WrongAmount,
}

#[derive(Default)]
struct Provider {
    mode: Mutex<Mode>,
    keys: Mutex<Vec<String>>,
}

fn session(id: Uuid, status: &str, paid: bool) -> Value {
    json!({"object":"checkout.session","id":format!("cs_test_{}",id.simple()),
        "mode":"payment","currency":"usd","amount_total":2150,"livemode":false,
        "client_reference_id":id,"status":status,"payment_status":if paid{"paid"}else{"unpaid"},
        "payment_intent":format!("pi_{}",id.simple()),"url":"https://checkout.stripe.com/test"})
}
fn completion(id: Uuid) -> Value {
    json!({"object":"event","id":format!("evt_{}",id.simple()),"type":"checkout.session.completed",
        "account":ACCOUNT,"livemode":false,"data":{"object":session(id,"complete",true)}})
}

impl Sessions for Provider {
    fn origin(&self) -> Option<String> {
        Some("http://127.0.0.1:5173".into())
    }
    async fn request(&self, args: &[&str]) -> Option<Value> {
        assert!(args.windows(2).any(|p| p == ["--stripe-account", ACCOUNT]));
        let mut mode = self.mode.lock().unwrap();
        if args[1] == "/v1/checkout/sessions" {
            assert_eq!(args[0], "post");
            let id: Uuid = args
                .iter()
                .find_map(|s| s.strip_prefix("client_reference_id="))
                .unwrap()
                .parse()
                .unwrap();
            assert_eq!(args[3], format!("oem-order-{id}"));
            self.keys.lock().unwrap().push(args[3].into());
            return (*mode != Mode::LostCreation).then(|| session(id, "open", false));
        }
        let path = args[1]
            .strip_prefix("/v1/checkout/sessions/cs_test_")
            .unwrap();
        if let Some(suffix) = path.strip_suffix("/expire") {
            assert_eq!(args[0], "post");
            assert_eq!(args[5], format!("expire-cs_test_{suffix}"));
            if *mode == Mode::CompletionWins {
                *mode = Mode::Paid;
            } else if *mode == Mode::ExpireConfirmed {
                *mode = Mode::Expired;
            }
            // A successful-looking expiry response alone never releases stock.
            return Some(session(suffix.parse().unwrap(), "expired", false));
        }
        assert_eq!(args[0], "get");
        let id = path.parse().unwrap();
        match *mode {
            Mode::LostLookup => None,
            Mode::Paid => Some(session(id, "complete", true)),
            Mode::ExpiredPaid => Some(session(id, "expired", true)),
            Mode::WrongSession | Mode::WrongAmount => {
                let mut response = session(id, "expired", false);
                if *mode == Mode::WrongSession {
                    response["id"] = json!("cs_test_foreign");
                } else {
                    response["amount_total"] = json!(2149);
                }
                Some(response)
            }
            Mode::Expired => Some(session(id, "expired", false)),
            _ => Some(session(id, "open", false)),
        }
    }
}

async fn setup(admin: &PgPool) -> (PgPool, Uuid, Uuid) {
    let pool = fixture(admin).await;
    sqlx::raw_sql(
        "UPDATE checkout_offers SET stock=1;
        INSERT INTO stripe_accounts(business_id,provider_account_id,state,checked_at,request_id)
        SELECT business_id,'acct_Race','ready',now(),gen_random_uuid() FROM products;",
    )
    .execute(admin)
    .await
    .unwrap();
    let a = draft(&pool, 1).await;
    let b = draft(&pool, 1).await;
    assert_ne!(a, b);
    (pool, a, b)
}

async fn attempt(pool: &PgPool, id: Uuid, provider: &Provider) -> u16 {
    let input = Input {
        order_id: id,
        paid_only: None,
        shipped: None,
        sellable_total: None,
    };
    let ctx = owner();
    let code = match start_with(pool, &ctx, input, provider).await {
        Ok(v) => {
            assert_eq!(v["total"], 2150);
            200
        }
        Err(e) => e.into_response().status().as_u16(),
    };
    println!("checkout {} {}", ctx.request_id, code);
    code
}

async fn stock(pool: &PgPool, expected: bool) {
    let app = create_router(AppState {
        pool: pool.clone(),
        local_only: true,
    });
    let response = app
        .oneshot(
            Request::get("/v1/storefront/product?store=cedar&sku=CANDLE")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    let listing: Value =
        serde_json::from_slice(&to_bytes(response.into_body(), 4096).await.unwrap()).unwrap();
    assert_eq!(listing["in_stock"], expected);
}

async fn age(admin: &PgPool, id: Uuid) {
    sqlx::query(
        "UPDATE checkout_orders SET created_at=now()-interval '16 minutes' WHERE order_id=$1",
    )
    .bind(id)
    .execute(admin)
    .await
    .unwrap();
}

async fn reconcile_once(pool: &PgPool, provider: &Provider) -> (i32, Vec<String>) {
    let mut alerts = vec![];
    let repairs = reconcile::orders(pool, ACCOUNT, false, false, provider, &mut alerts)
        .await
        .unwrap();
    (repairs, alerts)
}

#[sqlx::test(migrations = "./migrations")]
async fn last_unit(admin: PgPool) {
    let (pool, a, b) = setup(&admin).await;
    let provider = Provider::default();
    let (first, second) = tokio::join!(attempt(&pool, a, &provider), attempt(&pool, b, &provider));
    let (winner, loser) = match (first, second) {
        (200, 409) => (a, b),
        (409, 200) => (b, a),
        _ => panic!("unexpected checkout statuses {first} {second}"),
    };
    assert_eq!(provider.keys.lock().unwrap().len(), 1);
    stock(&pool, false).await;
    assert_eq!(attempt(&pool, winner, &provider).await, 200);
    assert_eq!(provider.keys.lock().unwrap().len(), 1);
    age(&admin, winner).await;
    for mode in [
        Mode::ExpireUnconfirmed,
        Mode::ExpiredPaid,
        Mode::WrongSession,
        Mode::WrongAmount,
    ] {
        *provider.mode.lock().unwrap() = mode;
        assert_eq!(
            reconcile_once(&pool, &provider).await.1,
            [format!("unverified:{winner}")]
        );
        assert_eq!(attempt(&pool, loser, &provider).await, 409);
        stock(&pool, false).await;
    }
    *provider.mode.lock().unwrap() = Mode::ExpireConfirmed;
    let (left, right) = tokio::join!(
        reconcile_once(&pool, &provider),
        reconcile_once(&pool, &provider)
    );
    assert_eq!(left, (0, vec![]));
    assert_eq!(right, (0, vec![]));
    stock(&pool, true).await;
    assert_eq!(attempt(&pool, winner, &provider).await, 409);
    *provider.mode.lock().unwrap() = Mode::Open;
    assert_eq!(attempt(&pool, loser, &provider).await, 200);
    assert!(replay::purchase(&pool, &completion(winner)).await.is_err());
    stock(&pool, false).await;
    let counts:(i64,i64,i64,i64)=sqlx::query_as("SELECT count(*) FILTER(WHERE released_at IS NULL),count(*) FILTER(WHERE released_at IS NOT NULL),(SELECT count(*) FROM payment_ledger),(SELECT count(*) FROM fulfillment_work) FROM checkout_orders").fetch_one(&admin).await.unwrap();
    assert_eq!(counts, (1, 1, 0, 0));
}

#[sqlx::test(migrations = "./migrations")]
async fn interrupted_checkout(admin: PgPool) {
    let (pool, a, b) = setup(&admin).await;
    let provider = Provider::default();
    *provider.mode.lock().unwrap() = Mode::LostCreation;
    assert_eq!(attempt(&pool, a, &provider).await, 503);
    assert_eq!(attempt(&pool, b, &provider).await, 409);
    assert_eq!(
        reconcile_once(&pool, &provider).await.1,
        [format!("unbound:{a}")]
    );
    *provider.mode.lock().unwrap() = Mode::LostLookup;
    assert_eq!(attempt(&pool, a, &provider).await, 503);
    assert_eq!(
        reconcile_once(&pool, &provider).await.1,
        [format!("unverified:{a}")]
    );
    let keys = provider.keys.lock().unwrap().clone();
    assert_eq!(keys, [format!("oem-order-{a}"), format!("oem-order-{a}")]);
    stock(&pool, false).await;
    age(&admin, a).await;
    *provider.mode.lock().unwrap() = Mode::CompletionWins;
    assert_eq!(reconcile_once(&pool, &provider).await, (2, vec![]));
    let event = completion(a);
    let (left, right) = tokio::join!(
        replay::purchase(&pool, &event),
        replay::purchase(&pool, &event)
    );
    assert!(left.is_ok() && right.is_ok());
    assert_eq!(reconcile_once(&pool, &provider).await, (0, vec![]));
    assert_eq!(attempt(&pool, b, &provider).await, 409);
    stock(&pool, false).await;
    let counts:(i64,i64,i64,i64)=sqlx::query_as("SELECT count(*),count(*) FILTER(WHERE released_at IS NULL AND paid_intent IS NOT NULL),(SELECT count(*) FROM payment_ledger WHERE action='capture'),(SELECT count(*) FROM fulfillment_work) FROM checkout_orders").fetch_one(&admin).await.unwrap();
    assert_eq!(counts, (1, 1, 1, 1));
}

#[sqlx::test(migrations = "./migrations")]
async fn elapsed_unbound_hold_needs_review(admin: PgPool) {
    let (pool, a, b) = setup(&admin).await;
    let provider = Provider::default();
    *provider.mode.lock().unwrap() = Mode::LostCreation;
    assert_eq!(attempt(&pool, a, &provider).await, 503);
    age(&admin, a).await;
    *provider.mode.lock().unwrap() = Mode::Open;
    assert_eq!(attempt(&pool, a, &provider).await, 409);
    assert_eq!(attempt(&pool, b, &provider).await, 409);
    let mut alerts = vec![];
    assert_eq!(
        reconcile::orders(&pool, ACCOUNT, false, true, &provider, &mut alerts)
            .await
            .unwrap(),
        0
    );
    assert_eq!(alerts, [format!("unbound:{a}")]);
    assert_eq!(provider.keys.lock().unwrap().len(), 1);
    stock(&pool, false).await;
}
