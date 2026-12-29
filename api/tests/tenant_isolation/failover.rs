use super::*;
use std::env;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

// The test binary doubles as a loopback-only API process. Never pass the SQLx
// administrator connection to a subprocess. EOF on the control pipe stops it.
#[tokio::test]
#[ignore = "launched by the failover drill only"]
async fn destination() {
    let port = env::var("DRILL_PORT").unwrap().parse().unwrap();
    let options = sqlx::postgres::PgConnectOptions::new()
        .host("127.0.0.1")
        .port(port)
        .database(&env::var("DRILL_DB").unwrap())
        .username("platform_runtime")
        .password("local_runtime_only");
    let pool = PgPoolOptions::new()
        .max_connections(4)
        .connect_with(options)
        .await
        .unwrap();
    assert!(platform_api::restricted(&pool).await.unwrap());
    sqlx::raw_sql("BEGIN; CREATE TEMP TABLE drill_probe(id int); INSERT INTO drill_probe VALUES (1); ROLLBACK;")
        .execute(&pool).await.unwrap();
    let app = create_router(AppState {
        pool: pool.clone(),
        local_only: true,
    });
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    println!("LISTEN {}", listener.local_addr().unwrap().port());
    let task = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let mut commands = BufReader::new(tokio::io::stdin()).lines();
    while let Some(command) = commands.next_line().await.unwrap() {
        assert_eq!(command, "disconnect");
        pool.close().await;
        println!("DISCONNECTED");
    }
    task.abort();
}

pub(super) async fn run(admin: &PgPool, starter: &std::ffi::OsStr) {
    use std::process::Stdio;
    let options = admin.connect_options();
    assert_eq!(options.get_host(), "127.0.0.1");
    let mut child = tokio::process::Command::new("node")
        .arg("../apps/dashboard/tests/two-stores.mjs")
        .arg("drill")
        .arg(starter)
        .env_clear()
        .env("PATH", env::var_os("PATH").unwrap())
        .env("HOME", env::var_os("HOME").unwrap())
        .env("DRILL_BIN", env::current_exe().unwrap())
        .env("DRILL_PORT", options.get_port().to_string())
        .env("DRILL_DB", options.get_database().unwrap())
        .kill_on_drop(true)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut logs = BufReader::new(child.stdout.take().unwrap()).lines();
    let mut lock = None;
    while let Some(line) = logs.next_line().await.unwrap() {
        println!("{line}");
        match line.as_str() {
            "BLOCK_DB" => {
                let mut tx = admin.begin().await.unwrap();
                sqlx::query("LOCK TABLE businesses IN ACCESS EXCLUSIVE MODE")
                    .execute(&mut *tx)
                    .await
                    .unwrap();
                lock = Some(tx);
            }
            "RESTORE_DB" => lock.take().unwrap().rollback().await.unwrap(),
            _ => continue,
        }
        child
            .stdin
            .as_mut()
            .unwrap()
            .write_all(b"ack\n")
            .await
            .unwrap();
    }
    assert!(child.wait().await.unwrap().success());
    assert!(lock.is_none());
    let counts:(i64,i64,i64,i64) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM orders), (SELECT count(*) FROM order_items),
        (SELECT count(*) FROM outbox_events), count(*) FROM orders o
        JOIN order_items i ON i.order_id=o.id AND i.business_id=o.business_id
        JOIN outbox_events e ON e.order_id=o.id AND e.business_id=o.business_id
        WHERE o.business_id=$1 AND i.product_id=$2 AND i.quantity=1 AND e.event_type='order.created'")
        .bind(A.business).bind(A.product).fetch_one(admin).await.unwrap();
    assert_eq!(counts, (1, 1, 1, 1));
    println!("confirmed one Cedar order, line and order.created event");
}

#[sqlx::test(migrations = "./migrations")]
#[ignore = "requires OEM_STARTER and local Playwright"]
async fn two_process_drill(admin: PgPool) {
    let runtime = setup(&admin).await;
    runtime.close().await;
    sqlx::raw_sql("UPDATE products SET unit_price_minor=2200,currency='USD' WHERE slug='birch-candle';
        INSERT INTO checkout_offers SELECT business_id,id,CASE WHEN slug='cedar-candle' THEN 1 ELSE 0 END,100,300,150 FROM products;
        INSERT INTO product_variants(business_id,product_id,sku,published)
        SELECT business_id,id,CASE WHEN slug='cedar-candle' THEN 'CANDLE' ELSE 'BIRCH' END,true FROM products;")
        .execute(&admin).await.unwrap();
    tokio::time::timeout(
        std::time::Duration::from_secs(150),
        run(&admin, &env::var_os("OEM_STARTER").unwrap()),
    )
    .await
    .unwrap();
}
