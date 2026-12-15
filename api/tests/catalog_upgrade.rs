use sqlx::PgPool;

#[sqlx::test(migrations = false)]
async fn upgrade_preserves_legacy_business(pool: PgPool) {
    sqlx::raw_sql(include_str!(
        "../migrations/202611220001_create_businesses.sql"
    ))
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query("INSERT INTO businesses (id, name) VALUES (gen_random_uuid(), 'Legacy fixture')")
        .execute(&pool)
        .await
        .unwrap();
    let mut tx = pool.begin().await.unwrap();
    for migration in sqlx::migrate!("./migrations").iter().skip(1) {
        sqlx::raw_sql(&migration.sql)
            .execute(&mut *tx)
            .await
            .unwrap();
    }
    let legacy: (String, bool) = sqlx::query_as("SELECT name, local_demo FROM businesses")
        .fetch_one(&mut *tx)
        .await
        .unwrap();
    assert_eq!(legacy, ("Legacy fixture".into(), false));
    tx.rollback().await.unwrap();
    let restored: (String, bool) =
        sqlx::query_as("SELECT name, to_regclass('public.products') IS NULL FROM businesses")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(restored, ("Legacy fixture".into(), true));
}
