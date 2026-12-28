use super::*;
use repository as repo;

struct Failure(Outcome);
impl Adapter for Failure {
    fn honors_key(&self, _: &str) -> bool {
        false
    }
    async fn send(&self, _: &Job) -> Outcome {
        self.0
    }
}

async fn take(pool: &PgPool, b: Uuid, adapter: &impl Adapter) -> Job {
    let Claim::Send(j) = claim(pool, b, adapter).await.unwrap() else {
        panic!("expected due job")
    };
    j
}
async fn expire(admin: &PgPool, id: Uuid) {
    sqlx::query("UPDATE notification_deliveries SET due_at=now()-interval '1 second' WHERE id=$1")
        .bind(id)
        .execute(admin)
        .await
        .unwrap();
}

// Continue paid_handoff after duplicate webhooks, concurrent shipping and denied transitions.
pub(crate) async fn exercise(admin: &PgPool, api: &PgPool, b: Uuid) {
    let mut rollback = admin.begin().await.unwrap();
    sqlx::query("INSERT INTO fulfillments(business_id,order_id,actor_id,request_id,status,quantity,tracking)
        SELECT business_id,id,actor_id,gen_random_uuid(),'ready_for_pickup',1,'' FROM orders
        WHERE NOT EXISTS(SELECT FROM fulfillments WHERE order_id=orders.id) LIMIT 1")
        .execute(&mut *rollback).await.unwrap();
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM notification_outbox")
            .fetch_one(&mut *rollback)
            .await
            .unwrap(),
        13
    );
    rollback.rollback().await.unwrap();
    let events:Value=sqlx::query_scalar("SELECT jsonb_object_agg(kind,n) FROM (SELECT kind,count(*) n FROM notification_outbox GROUP BY kind) x").fetch_one(admin).await.unwrap();
    assert_eq!(
        events,
        json!({"paid":7,"refunded":2,"ready_for_pickup":1,"picked_up":1,"shipped":1})
    );
    sqlx::raw_sql(include_str!("../../local/notification_worker.sql"))
        .execute(admin)
        .await
        .unwrap();
    let pool = &sqlx::postgres::PgPoolOptions::new()
        .max_connections(4)
        .connect_with(
            admin
                .connect_options()
                .as_ref()
                .clone()
                .username("notification_worker")
                .password("local_worker_only"),
        )
        .await
        .unwrap();
    assert!(crate::restricted(pool).await.unwrap());
    assert!(!repo::worker(api).await.unwrap());
    assert!(sqlx::query("SELECT * FROM payment_ledger")
        .execute(pool)
        .await
        .is_err());
    let other = Uuid::new_v4();
    let mut tx = repo::scoped(pool, other).await.unwrap();
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(id) FROM notification_outbox")
            .fetch_one(&mut *tx)
            .await
            .unwrap(),
        0
    );
    tx.commit().await.unwrap();
    let (x, y) = tokio::join!(repo::expand(pool, b), repo::expand(pool, b));
    assert_eq!(x.unwrap() + y.unwrap(), 24);
    let sim = Simulation(pool);
    let fail = Failure(Outcome::Transient);
    let lost = take(pool, b, &sim).await;
    assert!(matches!(sim.send(&lost).await, Outcome::Accepted));
    let unsafe_job = take(pool, b, &fail).await;
    let first = take(pool, b, &fail).await;
    let id = first.id;
    for outcome in [Outcome::Permanent, Outcome::Unknown] {
        let adapter = Failure(outcome);
        assert!(deliver(pool, take(pool, b, &adapter).await, &adapter)
            .await
            .unwrap());
    }
    let (x, y) = tokio::join!(once(pool, b, &sim), once(pool, b, &sim));
    assert_eq!(
        x.unwrap()["processed"].as_u64().unwrap() + y.unwrap()["processed"].as_u64().unwrap(),
        19
    );
    expire(admin, lost.id).await;
    let replay = take(pool, b, &sim).await;
    assert_eq!(lost.id, replay.id);
    assert!(!repo::finish(pool, &lost, "sent", "accepted", 0)
        .await
        .unwrap());
    assert!(deliver(pool, replay, &sim).await.unwrap());
    expire(admin, unsafe_job.id).await;
    assert!(matches!(claim(pool, b, &sim).await.unwrap(), Claim::Review));
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM notification_lab.receipts")
            .fetch_one(admin)
            .await
            .unwrap(),
        20
    );
    assert!(deliver(pool, first, &fail).await.unwrap());
    for delay in [60., 300., 1800.] {
        let seconds:f64=sqlx::query_scalar("SELECT extract(epoch FROM due_at-updated_at)::float8 FROM notification_deliveries WHERE id=$1 AND state='retry'").bind(id).fetch_one(admin).await.unwrap();
        assert!((delay * 0.89..delay * 1.11).contains(&seconds));
        assert!(matches!(claim(pool, b, &sim).await.unwrap(), Claim::Idle));
        expire(admin, id).await;
        let j = take(pool, b, &fail).await;
        assert_eq!(id, j.id);
        assert!(deliver(pool, j, &fail).await.unwrap());
    }
    let review = command(pool, &["notify-review".into(), b.to_string()])
        .await
        .unwrap();
    let rows = review.as_array().unwrap();
    assert_eq!(rows.len(), 4);
    for reason in ["permanent", "uncertain", "lease_expired", "exhausted"] {
        assert!(rows.iter().any(|r| r["reason"] == reason));
    }
    let run = ["notify-once".into(), b.to_string()];
    assert_eq!(command(pool, &run).await.unwrap()["processed"], 0);
    let repair = [
        "notify-repair".into(),
        b.to_string(),
        id.to_string(),
        "0".into(),
        "not-sent".into(),
        "CASE-1".into(),
    ];
    assert!(!repo::repair(pool, other, id, 0, false, "wrong")
        .await
        .unwrap());
    command(pool, &repair).await.unwrap();
    assert!(command(pool, &repair).await.is_err());
    assert!(
        repo::repair(pool, b, unsafe_job.id, 0, true, "manual-sent:CASE-2")
            .await
            .unwrap()
    );
    assert_eq!(command(pool, &run).await.unwrap()["processed"], 1);
    assert_eq!(sqlx::query_scalar::<_,i64>("SELECT count(*) FROM notification_history WHERE delivery_id=$1 AND state='sending' AND cycle=0").bind(id).fetch_one(admin).await.unwrap(),4);
    assert_eq!(repo::review(pool, b).await.unwrap().len(), 2);
}
