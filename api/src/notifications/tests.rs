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
        16
    );
    rollback.rollback().await.unwrap();
    let events:Value=sqlx::query_scalar("SELECT jsonb_object_agg(kind,n) FROM (SELECT kind,count(*) n FROM notification_outbox GROUP BY kind) x").fetch_one(admin).await.unwrap();
    assert_eq!(
        events,
        json!({"canceled":1,"paid":8,"refunded":2,"ready_for_pickup":2,"picked_up":1,"shipped":1})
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
    assert_eq!(x.unwrap() + y.unwrap(), 30);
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
        25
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
        26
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
    email_trace(admin, pool, b).await;
    push_trace(admin, api, pool, b).await;
}

#[test]
fn only_disposable_recipients() {
    for invalid in [
        "a@real.com",
        "a@b.test\r\nBcc:x@y.test",
        "a@b.test,c@d.test",
        "x@.test",
        "x y@test.test",
    ] {
        assert!(!email::local_address(invalid));
    }
    assert!(email::local_address("buyer+1@shop.test"));
}

async fn email_trace(admin: &PgPool, pool: &PgPool, b: Uuid) {
    use base64::{engine::general_purpose::STANDARD, Engine};
    use tokio::{
        io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
        net::TcpListener,
    };
    sqlx::raw_sql("INSERT INTO notification_lab.email_settings(business_id,store,pickup,mailbox,orders,low_stock,overdue_hours,enabled_at)
 VALUES('10000000-0000-4000-8000-000000000001','Cedar','Front desk, 12 Oak St, 9–5','team@example.test',true,50,24,'epoch');
 INSERT INTO fulfillment_work(business_id,order_id,queued_at)
 SELECT business_id,order_id,now()-interval '2 days' FROM checkout_orders c
 WHERE paid_intent IS NOT NULL AND shipped IS FALSE AND restocked=0
 AND NOT EXISTS(SELECT FROM fulfillments f WHERE f.order_id=c.order_id)
 AND NOT EXISTS(SELECT FROM refund_requests r WHERE r.order_id=c.order_id)
 AND NOT EXISTS(SELECT FROM fulfillment_work w WHERE w.order_id=c.order_id) LIMIT 1;").execute(admin).await.unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let smtp = email::Smtp {
        pool,
        port: listener.local_addr().unwrap().port(),
    };
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    let capture = tokio::spawn(async move {
        loop {
            let mut io = BufReader::new(listener.accept().await.unwrap().0);
            io.write_all(b"220 local\r\n").await.unwrap();
            for prefix in ["HELO ", "MAIL FROM:", "RCPT TO:", "DATA"] {
                let mut line = String::new();
                io.read_line(&mut line).await.unwrap();
                assert!(line.starts_with(prefix));
                io.write_all(if prefix == "DATA" {
                    b"354 data\r\n"
                } else {
                    b"250 okay\r\n"
                })
                .await
                .unwrap();
            }
            let mut raw = String::new();
            loop {
                let mut line = String::new();
                assert!(io.read_line(&mut line).await.unwrap() > 0);
                if line == ".\r\n" {
                    break;
                }
                raw.push_str(&line);
            }
            let (headers, body) = raw.split_once("\r\n\r\n").unwrap();
            let decoded =
                String::from_utf8(STANDARD.decode(body.replace("\r\n", "")).unwrap()).unwrap();
            tx.send(format!("{headers}\n{decoded}")).unwrap();
            if headers.contains("To: drop@example.test") {
                // Simulate a server that stores DATA but loses the acknowledgment.
                continue;
            }
            io.write_all(b"250 accepted\r\n").await.unwrap();
        }
    });
    assert_eq!(
        once(pool, Uuid::new_v4(), &smtp).await.unwrap()["processed"],
        0
    );
    let run = once(pool, b, &smtp).await.unwrap();
    once(pool, b, &smtp).await.unwrap();
    let messages: Vec<_> = std::iter::from_fn(|| rx.try_recv().ok()).collect();
    let subjects: Vec<_> = messages.iter().map(|m| m.lines().nth(2).unwrap()).collect();
    assert_eq!(messages.len(), 24, "{run} {subjects:?}");
    for (subject, detail, buyer, count) in [
        ("Order confirmed", "USD 36.00", true, 8),
        ("Refund issued", "refund of USD", true, 2),
        ("Order shipped", "Tracking number: TRACK", true, 1),
        ("Order canceled", "canceled", true, 1),
        ("Ready for pickup", "Front desk, 12 Oak St, 9–5", true, 1),
        ("Pickup complete", "picked up", true, 1),
        ("New paid order", "USD 36.00", false, 8),
        ("Low stock", "units available", false, 1),
        ("Fulfillment overdue", "unfulfilled", false, 1),
    ] {
        let to = if buyer { "buyer" } else { "team" };
        assert_eq!(
            messages
                .iter()
                .filter(
                    |m| m.contains(&format!("To: {to}@example.test\r\nSubject: {subject}\r\n"))
                        && m.contains(detail)
                )
                .count(),
            count,
            "{subject}"
        );
    }
    assert!(messages.iter().any(|m| m.contains("refund of USD 18.00")));
    assert_eq!(once(pool, b, &smtp).await.unwrap()["processed"], 0);
    sqlx::query("UPDATE notification_lab.email_settings SET low_stock=0")
        .execute(admin)
        .await
        .unwrap();
    assert_eq!(repo::expand_email(pool, b).await.unwrap(), 0);
    sqlx::query("UPDATE notification_lab.email_settings SET low_stock=50")
        .execute(admin)
        .await
        .unwrap();
    assert_eq!(repo::expand_email(pool, b).await.unwrap(), 1);
    sqlx::query("UPDATE notification_lab.email_settings SET mailbox=NULL,low_stock=0")
        .execute(admin)
        .await
        .unwrap();
    assert_eq!(once(pool, b, &smtp).await.unwrap()["processed"], 1);
    assert!(rx.try_recv().is_err());
    sqlx::query(
        "UPDATE notification_lab.email_settings SET mailbox='drop@example.test',low_stock=50",
    )
    .execute(admin)
    .await
    .unwrap();
    assert_eq!(once(pool, b, &smtp).await.unwrap()["processed"], 1);
    assert!(rx.try_recv().unwrap().contains("Low stock"));
    assert!(repo::review(pool, b)
        .await
        .unwrap()
        .iter()
        .any(|r| r["channel"] == "email" && r["state"] == "review" && r["reason"] == "uncertain"));
    assert_eq!(once(pool, b, &smtp).await.unwrap()["processed"], 0);
    assert!(rx.try_recv().is_err());
    capture.abort();
}

async fn push_trace(admin: &PgPool, api: &PgPool, pool: &PgPool, b: Uuid) {
    use axum::{body::Body, http::Request};
    use tower::ServiceExt;
    let device = Uuid::new_v4();
    let simulator = std::env::var("OEM_PUSH_SIMULATOR")
        .ok()
        .map(|x| Uuid::parse_str(&x).unwrap());
    sqlx::query(
        "INSERT INTO notification_devices(id,business_id,user_id,simulator)
 SELECT $1,business_id,user_id,$2 FROM memberships WHERE business_id=$3 AND role='owner'",
    )
    .bind(device)
    .bind(simulator.unwrap_or_else(Uuid::new_v4))
    .bind(b)
    .execute(admin)
    .await
    .unwrap();
    let app = crate::app::create_router(crate::state::AppState {
        pool: api.clone(),
        local_only: true,
    });
    for (token, scope, id, expected) in [
        ("invalid", b, device, 401),
        ("fixture-b", b, device, 403),
        ("fixture-a", Uuid::new_v4(), device, 403),
        ("fixture-a", b, Uuid::new_v4(), 403),
        ("fixture-a", b, device, 200),
    ] {
        let req = Request::post("/v1/notifications/ios")
            .header("authorization", format!("Bearer {token}"))
            .header("x-business-id", scope.to_string())
            .header("content-type", "application/json")
            .body(Body::from(
                json!({"device":id,"orders":true,"fulfillment":false,"management":true})
                    .to_string(),
            ))
            .unwrap();
        assert_eq!(app.clone().oneshot(req).await.unwrap().status(), expected);
    }
    // Fixture pairing predates the test orders. Three employee devices lose eligibility differently.
    sqlx::raw_sql("UPDATE notification_devices SET changed_at='epoch';
 UPDATE memberships SET status='active' WHERE role='employee';
 INSERT INTO notification_devices(business_id,user_id,simulator,orders,management,changed_at)
 SELECT business_id,user_id,gen_random_uuid(),true,true,'epoch' FROM memberships,generate_series(1,3) WHERE role='employee';")
 .execute(admin).await.unwrap();
    let devices: Vec<Uuid> = sqlx::query_scalar("SELECT id FROM notification_devices WHERE id<>$1")
        .bind(device)
        .fetch_all(admin)
        .await
        .unwrap();
    let employee = || {
        let request_id = Uuid::new_v4();
        crate::tenancy::Context {
            business: b,
            request_id,
            subject: crate::tenancy::Identity {
                provider: "firebase-emulator",
                uid: "packer".into(),
                email: None,
                email_verified: false,
                request_id,
            },
        }
    };
    let mut prefs = push::Preferences {
        device: devices[0],
        orders: true,
        fulfillment: false,
        management: true,
    };
    assert!(push::configure(api, employee(), &prefs).await.is_err());
    assert_eq!(repo::expand_push(pool, Uuid::new_v4()).await.unwrap(), 0);
    for _ in 0..3 {
        repo::expand_push(pool, b).await.unwrap();
    }
    assert_eq!(repo::expand_push(pool, b).await.unwrap(), 0);
    let count = sqlx::query_scalar::<_, i64>(
        "SELECT count(*) FROM notification_deliveries WHERE channel='ios' AND destination<>$1",
    )
    .bind(device.to_string())
    .fetch_one(admin)
    .await
    .unwrap();
    assert_eq!(count, 24);
    prefs.management = false;
    prefs.orders = false;
    assert!(push::configure(api, employee(), &prefs).await.is_ok());
    sqlx::query("UPDATE notification_devices SET revoked_at=now() WHERE id=$1")
        .bind(devices[1])
        .execute(admin)
        .await
        .unwrap();
    let eligible = || async {
        sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM notification_lab.push_targets WHERE destination<>$1",
        )
        .bind(device.to_string())
        .fetch_one(&mut **repo::scoped(pool, b).await.as_mut().unwrap())
        .await
        .unwrap()
    };
    assert_eq!(eligible().await, 8);
    sqlx::query("UPDATE memberships SET status='revoked' WHERE role='employee'")
        .execute(admin)
        .await
        .unwrap();
    assert!(push::configure(api, employee(), &prefs).await.is_err());
    assert_eq!(eligible().await, 0);
    let adapter = push::Simulator(pool);
    let mut accepted = false;
    let mut suppressed = 0;
    while let Claim::Send(j) = claim(pool, b, &adapter).await.unwrap() {
        if let Some((target, _)) = repo::target(pool, &j).await.unwrap() {
            if !accepted && simulator.is_some() {
                assert_eq!(Some(target), simulator);
                assert!(deliver(pool, j, &adapter).await.unwrap());
                assert_eq!(sqlx::query_scalar::<_,i64>("SELECT count(*) FROM notification_deliveries WHERE channel='ios' AND state='sent'").fetch_one(admin).await.unwrap(),1);
                accepted = true;
                continue;
            }
            sqlx::query("UPDATE notification_devices SET revoked_at=now() WHERE id=$1")
                .bind(device)
                .execute(admin)
                .await
                .unwrap();
        }
        assert!(repo::target(pool, &j).await.unwrap().is_none());
        assert!(deliver(pool, j, &adapter).await.unwrap());
        suppressed += 1;
    }
    assert_eq!(accepted, simulator.is_some());
    assert!(suppressed >= 34);
    assert_eq!(once(pool, b, &adapter).await.unwrap()["processed"], 0);
}
