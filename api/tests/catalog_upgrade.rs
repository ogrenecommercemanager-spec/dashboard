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

// An upgrade may encounter businesses where the founding user has already
// left. Never revive that user's authority while assigning a primary owner.
#[sqlx::test(migrations = false)]
async fn upgrade_preserves_successor_and_revoked_founder(pool: PgPool) {
    let mut tx = pool.begin().await.unwrap();
    let migrations = sqlx::migrate!("./migrations");
    let mut seeded = false;
    for migration in migrations.iter() {
        if migration.version == 202612150009 {
            sqlx::raw_sql("
            INSERT INTO users(id,auth_provider,provider_subject) VALUES
             ('20000000-0000-4000-8000-000000000001','firebase-emulator','founder'),
             ('20000000-0000-4000-8000-000000000002','firebase-emulator','successor');
            INSERT INTO businesses(id,name,created_by,creation_key)
             SELECT gen_random_uuid(),'Existing',id,gen_random_uuid() FROM users WHERE provider_subject='founder';
            INSERT INTO memberships(id,business_id,user_id,role,status)
             SELECT gen_random_uuid(),b.id,u.id,'owner','active' FROM businesses b CROSS JOIN users u
             WHERE u.provider_subject='successor';
            UPDATE memberships SET status='revoked' WHERE user_id=(SELECT id FROM users WHERE provider_subject='founder');
            ").execute(&mut *tx).await.unwrap();
            seeded = true;
        }
        sqlx::raw_sql(&migration.sql)
            .execute(&mut *tx)
            .await
            .unwrap();
    }
    assert!(seeded);
    let result: (String, String, String) = sqlx::query_as(
        "SELECT founder.provider_subject,m.status,primary_user.provider_subject
      FROM businesses b JOIN users founder ON founder.id=b.created_by
      JOIN memberships m ON m.business_id=b.id AND m.user_id=founder.id
      JOIN users primary_user ON primary_user.id=b.primary_owner_id",
    )
    .fetch_one(&mut *tx)
    .await
    .unwrap();
    assert_eq!(
        result,
        ("founder".into(), "revoked".into(), "successor".into())
    );
    tx.commit().await.unwrap();
}
