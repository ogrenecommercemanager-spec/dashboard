//! Check the storage and HTTP boundaries together. Each case gets its own order
//! key so shrinking a failing input cannot replay an earlier successful case.
use super::{counts, post, setup, A, CEDAR, SAGE};
use proptest::{
    prelude::*,
    test_runner::{RngSeed, TestCaseResult, TestRunner},
};
use serde_json::{json, Value};
use sqlx::PgPool;
use uuid::Uuid;

#[derive(Debug)]
struct Case {
    price: i32,
    quantity: i32,
    invalid_quantity: Value,
    currency: &'static str,
}

fn cases() -> impl Strategy<Value = Case> {
    (
        0..=i32::MAX,
        1..=i32::MAX,
        prop_oneof![
            (i32::MIN..=0).prop_map(Value::from),
            (i64::from(i32::MAX) + 1..=i64::MAX).prop_map(Value::from),
            (0..=i32::MAX).prop_map(|n| json!(f64::from(n) + 0.5)),
        ],
        prop::sample::select(vec!["USD", "CAD", "JPY", "KWD"]),
    )
        .prop_map(|(price, quantity, invalid_quantity, currency)| Case {
            price,
            quantity,
            invalid_quantity,
            currency,
        })
}

async fn check(admin: &PgPool, pool: &PgPool, case: Case) -> TestCaseResult {
    let Case {
        price,
        quantity,
        invalid_quantity,
        currency,
    } = case;
    let key = Uuid::new_v4().to_string();
    let before = counts(admin).await;
    let body = |qty: Value| {
        json!({"items":[
            {"product_id":CEDAR,"quantity":1},
            {"product_id":SAGE,"quantity":qty}
        ]})
    };

    // A valid first line must never survive a rejected second line.
    let invalid = post(pool, "a", A, &key, &body(invalid_quantity)).await;
    prop_assert_eq!(invalid.0, 400);
    prop_assert_eq!(counts(admin).await, before);

    let negative = -price - 1;
    let err = sqlx::query("UPDATE products SET unit_price_minor=$1 WHERE slug='sage'")
        .bind(negative)
        .execute(admin)
        .await
        .unwrap_err();
    prop_assert_eq!(
        err.as_database_error().unwrap().constraint(),
        Some("product_price_pair")
    );

    // Both snapshots are inserted before the service checks currency equality.
    sqlx::query("UPDATE products SET unit_price_minor=$1, currency='EUR' WHERE slug='sage'")
        .bind(price)
        .execute(admin)
        .await
        .unwrap();
    sqlx::query("UPDATE products SET currency=$1 WHERE slug='cedar-candle'")
        .bind(currency)
        .execute(admin)
        .await
        .unwrap();
    let valid = body(json!(quantity));
    let mixed = post(pool, "a", A, &key, &valid).await;
    prop_assert_eq!(mixed.0, 400);
    prop_assert_eq!(counts(admin).await, before);

    sqlx::query("UPDATE products SET currency=$1 WHERE slug='sage'")
        .bind(currency)
        .execute(admin)
        .await
        .unwrap();
    let saved = post(pool, "a", A, &key, &valid).await;
    prop_assert_eq!(saved.0, 201);
    let line = &saved.1["items"][1];
    prop_assert_eq!(&line["product_id"], SAGE);
    prop_assert_eq!(&line["unit_price_minor"], price);
    prop_assert_eq!(&line["quantity"], quantity);
    prop_assert_eq!(&line["currency"], currency);

    // The runtime cannot edit snapshots at all. Use the isolated test owner
    // to exercise the underlying column constraints independently of grants.
    let order_id = Uuid::parse_str(saved.1["id"].as_str().unwrap()).unwrap();
    for (statement, value, constraint) in [
        (
            "UPDATE order_items SET quantity=$1 WHERE order_id=$2",
            1 - quantity,
            "order_items_quantity_check",
        ),
        (
            "UPDATE order_items SET unit_price_minor=$1 WHERE order_id=$2",
            negative,
            "order_items_unit_price_minor_check",
        ),
    ] {
        let err = sqlx::query(statement)
            .bind(value)
            .bind(order_id)
            .execute(admin)
            .await
            .unwrap_err();
        prop_assert_eq!(
            err.as_database_error().unwrap().constraint(),
            Some(constraint)
        );
    }

    // Reprice without overflowing at either boundary. A retry reads the snapshot.
    sqlx::query("UPDATE products SET unit_price_minor=$1 WHERE slug='sage'")
        .bind(i32::MAX - price)
        .execute(admin)
        .await
        .unwrap();
    let replay = post(pool, "a", A, &key, &valid).await;
    prop_assert_eq!(replay, saved);
    let changed = body(json!(if quantity == 1 { 2 } else { 1 }));
    prop_assert_eq!(post(pool, "a", A, &key, &changed).await.0, 409);
    prop_assert_eq!(
        counts(admin).await,
        (before.0 + 1, before.1 + 2, before.2 + 1)
    );
    Ok(())
}

#[sqlx::test(migrations = "./migrations")]
async fn price_and_quantity_invariants(admin: PgPool) {
    let pool = setup(&admin).await;
    for (price, quantity, invalid_quantity) in [
        (0, 1, json!(0)),
        (i32::MAX, i32::MAX, json!(2147483648_i64)),
        (1, 2, json!(-1)),
        (99, 3, json!(1.5)),
    ] {
        check(
            &admin,
            &pool,
            Case {
                price,
                quantity,
                invalid_quantity,
                currency: "USD",
            },
        )
        .await
        .unwrap();
    }

    // Proptest runs synchronous callbacks. Keep SQLx on the existing Tokio runtime.
    let runtime = tokio::runtime::Handle::current();
    let db = pool.clone();
    tokio::task::spawn_blocking(move || {
        let mut runner = TestRunner::new(ProptestConfig {
            cases: 48,
            rng_seed: RngSeed::Fixed(2601),
            failure_persistence: None,
            ..ProptestConfig::default()
        });
        runner
            .run(&cases(), |case| runtime.block_on(check(&admin, &db, case)))
            .unwrap();
    })
    .await
    .unwrap();
    pool.close().await;
}
