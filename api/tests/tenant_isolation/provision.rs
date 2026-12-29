use super::*;
use platform_api::storefronts::LocalProvider;
use std::{env, process::Stdio};
use tokio::io::{AsyncBufReadExt, BufReader};

#[sqlx::test(migrations = "./migrations")]
#[ignore = "requires the matching OEM_STARTER, Git and Playwright"]
async fn private_previews(admin: PgPool) {
    exercise(admin, "preview").await;
}

#[sqlx::test(migrations = "./migrations")]
#[ignore = "local release simulation with Git and Playwright"]
async fn independent_release(admin: PgPool) {
    exercise(admin, "release").await;
}

#[sqlx::test(migrations = "./migrations")]
#[ignore = "local domain registrar, DNS and subscription exercise"]
async fn managed_domains(admin: PgPool) {
    exercise(admin, "domains").await;
}
#[sqlx::test(migrations = "./migrations")]
#[ignore = "two-store rollback and targeted upgrade with the local adapter"]
async fn recovery_upgrade(admin: PgPool) {
    exercise(admin, "recovery").await;
}

async fn exercise(admin: PgPool, mode: &str) {
    let pool = setup(&admin).await;
    sqlx::raw_sql("UPDATE products SET unit_price_minor=2200,currency='USD' WHERE slug='birch-candle';
        INSERT INTO checkout_offers SELECT business_id,id,CASE WHEN slug='cedar-candle' THEN 1 ELSE 0 END,100,300,150 FROM products;
        INSERT INTO product_variants(business_id,product_id,sku,published)
        SELECT business_id,id,CASE WHEN slug='cedar-candle' THEN 'CANDLE' ELSE 'BIRCH' END,true FROM products;
        INSERT INTO memberships(id,user_id,business_id,role,status) VALUES
        (gen_random_uuid(),'20000000-0000-4000-8000-000000000002','10000000-0000-4000-8000-000000000001','owner','revoked');")
        .execute(&admin).await.unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let capability = Uuid::new_v4();
    let mut child = tokio::process::Command::new("node")
        .arg("../apps/dashboard/tests/two-stores.mjs")
        .arg(format!("http://{}", listener.local_addr().unwrap()))
        .arg(env::var_os("OEM_STARTER").unwrap())
        .arg("provision")
        .arg(mode)
        .env_clear()
        .env("HOME", env::var_os("HOME").unwrap())
        .env("PATH", env::var_os("PATH").unwrap())
        .env("PREVIEW_SESSION", capability.to_string())
        .stdout(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .unwrap();
    let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();
    let ports = lines.next_line().await.unwrap().unwrap();
    let [preview_port, adapter_port]: [u16; 2] = serde_json::from_str(&ports).unwrap();
    let app = create_router(AppState {
        pool: pool.clone(),
        local_only: true,
    })
    .layer(axum::Extension(LocalProvider {
        preview_port,
        adapter_port,
        capability,
    }));
    let task = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    while let Some(line) = lines.next_line().await.unwrap() {
        println!("{line}");
    }
    assert!(child.wait().await.unwrap().success());
    task.abort();
    if mode == "domains" {
        assert_eq!(
            sqlx::query_scalar::<_, i64>("SELECT count(*) FROM domain_records")
                .fetch_one(&pool)
                .await
                .unwrap(),
            0
        );
        assert_eq!(
            sqlx::query_scalar::<_, i64>("SELECT count(*) FROM domain_records WHERE claimed")
                .fetch_one(&admin)
                .await
                .unwrap(),
            0
        );
    }
    let rows:Vec<(Uuid,String)>=sqlx::query_as("SELECT business_id,preview_domain FROM storefronts WHERE primary_domain IS NULL AND status='ready' AND starter_version='06.3' ORDER BY business_id").fetch_all(&admin).await.unwrap();
    assert_eq!(
        rows,
        vec![
            (A.business, format!("cedar.localhost:{preview_port}")),
            (B.business, format!("birch.localhost:{preview_port}"))
        ]
    );
    for (actor, scope, count) in [(A, A, 1), (A, B, 0), (B, A, 0), (B, B, 1)] {
        let mut tx = pool.begin().await.unwrap();
        sqlx::query(
            "SELECT set_config('app.subject',$1,true),set_config('app.business_id',$2,true)",
        )
        .bind(actor.subject)
        .bind(scope.business.to_string())
        .execute(&mut *tx)
        .await
        .unwrap();
        if mode == "domains" {
            let updated =
                sqlx::query("UPDATE domain_records SET claimed=false WHERE business_id<>$1")
                    .bind(actor.business)
                    .execute(&mut *tx)
                    .await
                    .unwrap();
            assert_eq!(updated.rows_affected(), 0);
            if count == 0 {
                assert_eq!(
                    sqlx::query_scalar::<_, i64>("SELECT count(*) FROM domain_records")
                        .fetch_one(&mut *tx)
                        .await
                        .unwrap(),
                    0
                );
            }
        }
        let visible: i64 = sqlx::query_scalar("SELECT count(*) FROM storefronts")
            .fetch_one(&mut *tx)
            .await
            .unwrap();
        assert_eq!(visible, count);
        let updated = sqlx::query("UPDATE storefronts SET status='failed' WHERE business_id<>$1")
            .bind(actor.business)
            .execute(&mut *tx)
            .await
            .unwrap();
        assert_eq!(updated.rows_affected(), 0);
        tx.rollback().await.unwrap();
    }
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM storefronts")
            .fetch_one(&pool)
            .await
            .unwrap(),
        0
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn preview_provider_disabled_by_default(admin: PgPool) {
    let pool = setup(&admin).await;
    for (local_only, status) in [(true, 503), (false, 404)] {
        let app = create_router(AppState {
            pool: pool.clone(),
            local_only,
        });
        let request = Request::post("/v1/storefronts")
            .header("Authorization", "Bearer fixture-a")
            .header("X-Business-Id", A.business.to_string())
            .body(Body::empty())
            .unwrap();
        assert_eq!(app.oneshot(request).await.unwrap().status(), status);
    }
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM storefronts")
            .fetch_one(&admin)
            .await
            .unwrap(),
        0
    );
}
