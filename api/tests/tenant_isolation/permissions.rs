//! Exercise the actual PostgreSQL login, independently of repository filters.
use super::{setup, Store, A, B};
use sqlx::{Connection, PgConnection, PgPool};
use uuid::Uuid;

#[sqlx::test(migrations = "./migrations")]
async fn runtime_access_matches_reviewed_tables_and_columns(admin: PgPool) {
    let pool = setup(&admin).await;
    let tables: Vec<(String, bool)> = sqlx::query_as(
        "SELECT c.relname::text, c.relrowsecurity AND c.relforcerowsecurity
            AND row_security_active(c.oid)
            AND EXISTS (SELECT FROM pg_policy WHERE polrelid=c.oid)
            AND NOT pg_has_role(current_user,c.relowner,'MEMBER')
            AND NOT has_table_privilege(c.oid,'DELETE,TRUNCATE,TRIGGER,MAINTAIN')
         FROM pg_class c
         WHERE c.relnamespace='public'::regnamespace AND c.relkind IN ('r','p')
           AND c.relname <> '_sqlx_migrations' ORDER BY c.relname",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    // A new table requires an explicit decision about its access and tests.
    let expected = [
        "agent_controls",
        "agent_events",
        "agent_reviews",
        "audit_events",
        "billing_exemptions",
        "billing_failures",
        "billing_notices",
        "billing_reviews",
        "billing_schedules",
        "billing_setup",
        "businesses",
        "catalog_drafts",
        "checkout_offers",
        "checkout_orders",
        "delegated_agent_grants",
        "domain_records",
        "fulfillment_work",
        "fulfillments",
        "generation_allowances",
        "generation_usage",
        "inventory_movements",
        "invitations",
        "memberships",
        "merchant_transfers",
        "notification_contacts",
        "notification_deliveries",
        "notification_devices",
        "notification_history",
        "notification_outbox",
        "onboarding_rehearsals",
        "onboarding_sessions",
        "onboarding_step_events",
        "order_items",
        "orders",
        "outbox_events",
        "payment_exceptions",
        "payment_ledger",
        "pricing_access",
        "pricing_events",
        "product_variants",
        "products",
        "provisioning_operations",
        "refund_requests",
        "statement_inputs",
        "storefronts",
        "stripe_accounts",
        "stripe_events",
        "trial_events",
        "users",
        "verification_challenges",
    ];
    assert_eq!(
        tables.iter().map(|(t, _)| t.as_str()).collect::<Vec<_>>(),
        expected
    );
    for (table, protected) in tables {
        assert!(
            protected,
            "missing protection or excessive privilege on {table}"
        );
        let columns: Vec<(String, bool, bool, bool, bool)> = sqlx::query_as(
            "SELECT attname::text,
                has_column_privilege(attrelid,attnum,'SELECT'),
                has_column_privilege(attrelid,attnum,'INSERT'),
                has_column_privilege(attrelid,attnum,'UPDATE'),
                has_column_privilege(attrelid,attnum,'REFERENCES')
             FROM pg_attribute WHERE attrelid=$1::text::regclass
                AND attnum>0 AND NOT attisdropped",
        )
        .bind(&table)
        .fetch_all(&pool)
        .await
        .unwrap();
        assert!(!columns.is_empty());
        for (name, read, insert, update, reference) in columns {
            let column = name.as_str();
            let may_insert = match table.as_str() {
                "onboarding_rehearsals" => matches!(
                    column,
                    "business_id" | "order_id" | "payment_id" | "amount_minor"
                ),
                "provisioning_operations" => {
                    matches!(column, "business_id" | "repo_id" | "correlation_id")
                }
                "catalog_drafts" => matches!(
                    column,
                    "business_id" | "id" | "source" | "brief" | "generator" | "suggestion"
                ),
                "generation_usage" => matches!(column, "business_id" | "draft_id" | "actor_id"),
                "generation_allowances" => column == "actor_id",
                "onboarding_sessions" => matches!(column, "business_id" | "challenge_id"),
                "onboarding_step_events" => {
                    matches!(column, "business_id" | "request_id" | "step" | "version")
                }
                "verification_challenges" => column == "user_id",
                "domain_records" => {
                    matches!(column, "business_id" | "hostname" | "claimed" | "state")
                }
                "storefronts" => matches!(
                    column,
                    "business_id" | "starter_version" | "preview_domain" | "request_id"
                ),
                "notification_contacts" => true,
                "notification_outbox" => {
                    matches!(column, "business_id" | "order_id" | "kind" | "source_key")
                }
                "fulfillments" => matches!(
                    column,
                    "business_id"
                        | "order_id"
                        | "actor_id"
                        | "request_id"
                        | "status"
                        | "quantity"
                        | "tracking"
                ),
                "inventory_movements" => matches!(
                    column,
                    "business_id"
                        | "product_id"
                        | "actor_id"
                        | "request_id"
                        | "before_stock"
                        | "after_stock"
                        | "version"
                ),
                "payment_exceptions" => matches!(
                    column,
                    "business_id"
                        | "account"
                        | "reference"
                        | "kind"
                        | "order_id"
                        | "amount"
                        | "fee_id"
                        | "credit"
                ),
                "fulfillment_work" => matches!(column, "business_id" | "order_id"),
                "merchant_transfers" => matches!(
                    column,
                    "business_id" | "request_id" | "actor_id" | "destination" | "cents" | "reason"
                ),
                "refund_requests" => matches!(
                    column,
                    "units"
                        | "business_id"
                        | "order_id"
                        | "prior"
                        | "amount"
                        | "actor_id"
                        | "fee_id"
                        | "fee_credit"
                ),
                "billing_failures" => {
                    matches!(column, "business_id" | "invoice_id" | "period_start")
                }
                "billing_notices" => matches!(
                    column,
                    "business_id" | "period_start" | "stage" | "actor_id"
                ),
                "billing_schedules" => matches!(
                    column,
                    "business_id"
                        | "actor_id"
                        | "request_id"
                        | "price_id"
                        | "first_due"
                        | "monthly_cents"
                ),
                "payment_ledger" => matches!(
                    column,
                    "business_id"
                        | "subscription_id"
                        | "period_start"
                        | "paid_at"
                        | "scope"
                        | "action"
                        | "provider_id"
                        | "order_id"
                        | "amount_minor"
                        | "event_id"
                ),
                "checkout_orders" => matches!(
                    column,
                    "business_id"
                        | "order_id"
                        | "product_id"
                        | "quantity"
                        | "account"
                        | "merchandise"
                        | "discount"
                        | "shipping"
                        | "tax"
                        | "rate"
                        | "fee"
                ),
                "billing_setup" => matches!(
                    column,
                    "business_id" | "customer_id" | "session_id" | "request_id"
                ),
                "stripe_accounts" => {
                    matches!(column, "business_id" | "provider_account_id" | "request_id")
                }
                "stripe_events" => matches!(
                    column,
                    "event_id" | "provider_account_id" | "request_id" | "result"
                ),
                "agent_controls" => true,
                "agent_reviews" => matches!(
                    column,
                    "business_id"
                        | "revision"
                        | "grant_id"
                        | "product_id"
                        | "product_version"
                        | "reviewer"
                        | "request_id"
                        | "decision"
                        | "previous_copy"
                ),
                "agent_events" => matches!(
                    column,
                    "id" | "business_id"
                        | "actor_id"
                        | "grant_id"
                        | "product_id"
                        | "request_id"
                        | "action"
                        | "description"
                        | "slot"
                ),
                "delegated_agent_grants" => matches!(
                    column,
                    "id" | "business_id"
                        | "product_id"
                        | "membership_id"
                        | "granted_by"
                        | "token_hash"
                ),
                "invitations" => matches!(
                    column,
                    "id" | "business_id" | "invited_by" | "email" | "role" | "code_hash"
                ),
                "users" => matches!(column, "id" | "auth_provider" | "provider_subject"),
                "memberships" => {
                    matches!(column, "id" | "user_id" | "business_id" | "role" | "status")
                }
                "trial_events" => matches!(
                    column,
                    "business_id" | "revision" | "actor_id" | "request_id" | "ends_at"
                ),
                "pricing_events" => matches!(
                    column,
                    "business_id"
                        | "revision"
                        | "actor_id"
                        | "side"
                        | "action"
                        | "plan"
                        | "variant"
                        | "request_id"
                ),
                "products" => matches!(
                    column,
                    "id" | "business_id" | "name" | "slug" | "unit_price_minor" | "currency"
                ),
                "audit_events" => matches!(
                    column,
                    "business_id"
                        | "actor_id"
                        | "product_id"
                        | "invitation_id"
                        | "membership_id"
                        | "action"
                        | "request_id"
                ),
                "businesses" | "orders" | "order_items" | "outbox_events" => true,
                _ => false,
            };
            let may_update = (table == "provisioning_operations"
                && matches!(column, "correlation_id" | "attempts" | "updated_at"))
                || (table == "catalog_drafts"
                    && matches!(
                        column,
                        "status"
                            | "product_id"
                            | "approved_name"
                            | "description"
                            | "price"
                            | "stock"
                    ))
                || (table == "generation_allowances" && column == "used")
                || (table == "verification_challenges" && column == "used_at")
                || (table == "onboarding_sessions"
                    && matches!(
                        column,
                        "legal_confirmed"
                            | "contact"
                            | "tax_confirmed"
                            | "shipping_minor"
                            | "launched_at"
                            | "current_step"
                            | "version"
                            | "timezone"
                            | "reference"
                            | "last_error"
                            | "updated_at"
                    ))
                || (table == "domain_records"
                    && matches!(column, "claimed" | "state" | "updated_at"))
                || (table == "storefronts"
                    && matches!(
                        column,
                        "status" | "request_id" | "updated_at" | "primary_domain"
                    ))
                || (table == "notification_devices"
                    && matches!(column, "orders" | "fulfillment" | "management"))
                || (table == "checkout_offers" && column == "stock")
                || (table == "payment_exceptions" && column == "fee_refund")
                || (table == "merchant_transfers"
                    && matches!(column, "provider_id" | "confirmed_at"))
                || (table == "fulfillment_work" && column == "canceled_at")
                || (table == "refund_requests" && matches!(column, "refund_id" | "fee_refund_id"))
                || (table == "billing_schedules" && column == "subscription_id")
                || (table == "checkout_orders"
                    && matches!(
                        column,
                        "restocked"
                            | "shipped"
                            | "released_at"
                            | "session_id"
                            | "paid_intent"
                            | "event_id"
                    ))
                || (table == "billing_setup"
                    && matches!(column, "method_id" | "session_id" | "request_id"))
                || (table == "users" && matches!(column, "closed_at" | "closed_request_id"))
                || (table == "stripe_accounts"
                    && matches!(
                        column,
                        "state" | "checked_at" | "request_id" | "payout_warning_at"
                    ))
                || (table == "businesses" && column == "primary_owner_id")
                || (table == "agent_controls" && column == "mode")
                || (table == "delegated_agent_grants" && column == "revoked_at")
                || (table == "memberships" && matches!(column, "role" | "status"))
                || (table == "invitations"
                    && matches!(column, "accepted_at" | "accepted_by" | "cancelled_at"))
                || table == "products"
                    && matches!(column, "name" | "slug" | "unit_price_minor" | "currency");
            assert_eq!(
                (read, insert, update, reference),
                (
                    (table == "notification_devices" && matches!(column, "id" | "business_id"))
                        || (table != "audit_events" && !table.starts_with("notification_")),
                    may_insert,
                    may_update,
                    false
                ),
                "{table}.{column}"
            );
        }
    }
    pool.close().await;
}

async fn context(db: &mut PgConnection, owner: Store, scope: Store) {
    sqlx::query("SELECT set_config('app.subject',$1,true),set_config('app.business_id',$2,true)")
        .bind(owner.subject)
        .bind(scope.business.to_string())
        .execute(db)
        .await
        .unwrap();
}

// Each expected database error aborts its own savepoint only. Distinguish row
// or grant denials from the composite FK guarding a cross-business reference.
async fn denied(db: &mut PgConnection, statement: &str, params: &[Uuid], code: &str) {
    let mut point = db.begin().await.unwrap();
    let mut query = sqlx::query(statement);
    for id in params {
        query = query.bind(*id);
    }
    let error = query.execute(&mut *point).await.unwrap_err();
    assert_eq!(
        error.as_database_error().unwrap().code().as_deref(),
        Some(code),
        "{statement}: {error}"
    );
    point.rollback().await.unwrap();
}

const AUDIT: &str = "INSERT INTO audit_events(business_id,actor_id,product_id,action,request_id)
    VALUES ($1,$2,$3,'product.updated',gen_random_uuid())";
const ORDER: &str = "INSERT INTO orders(business_id,actor_id,id,request_id,idempotency_key)
    VALUES ($1,$2,$3,gen_random_uuid(),gen_random_uuid())";
const LINE:&str="INSERT INTO order_items(business_id,order_id,product_id,name,slug,quantity,unit_price_minor,currency)
    VALUES ($1,$2,$3,'Fixture','fixture',1,500,'USD')";
const EVENT: &str =
    "INSERT INTO outbox_events(business_id,order_id,event_type) VALUES ($1,$2,'order.created')";

#[derive(Clone, Copy)]
struct Owner {
    store: Store,
    actor: Uuid,
    order: Uuid,
    open: Uuid,
}

async fn seed(pool: &PgPool, store: Store) -> Owner {
    let mut tx = pool.begin().await.unwrap();
    context(&mut tx, store, store).await;
    let actors: Vec<Uuid> = sqlx::query_scalar("SELECT id FROM users")
        .fetch_all(&mut *tx)
        .await
        .unwrap();
    assert_eq!(actors.len(), 1);
    let actor = actors[0];
    let memberships: Vec<(Uuid, Uuid)> =
        sqlx::query_as("SELECT user_id,business_id FROM memberships")
            .fetch_all(&mut *tx)
            .await
            .unwrap();
    assert_eq!(memberships, [(actor, store.business)]);
    let order = Uuid::new_v4();
    let open = Uuid::new_v4();
    // Successful controls also leave a second, unpublished order. Negative
    // inserts must fail on tenant checks, never on a duplicate key.
    for id in [order, open] {
        sqlx::query(ORDER)
            .bind(store.business)
            .bind(actor)
            .bind(id)
            .execute(&mut *tx)
            .await
            .unwrap();
    }
    sqlx::query(AUDIT)
        .bind(store.business)
        .bind(actor)
        .bind(store.product)
        .execute(&mut *tx)
        .await
        .unwrap();
    sqlx::query(LINE)
        .bind(store.business)
        .bind(order)
        .bind(store.product)
        .execute(&mut *tx)
        .await
        .unwrap();
    sqlx::query(EVENT)
        .bind(store.business)
        .bind(order)
        .execute(&mut *tx)
        .await
        .unwrap();
    tx.commit().await.unwrap();
    Owner {
        store,
        actor,
        order,
        open,
    }
}

async fn assert_hidden(db: &mut PgConnection) {
    for table in [
        "businesses",
        "products",
        "orders",
        "order_items",
        "outbox_events",
    ] {
        let count: i64 = sqlx::query_scalar(&format!("SELECT count(*) FROM {table}"))
            .fetch_one(&mut *db)
            .await
            .unwrap();
        assert_eq!(count, 0, "{table}");
    }
}

async fn assert_writes_denied(db: &mut PgConnection, actor: Uuid, target: Owner) {
    let Store {
        business, product, ..
    } = target.store;
    denied(db, AUDIT, &[business, actor, product], "42501").await;
    denied(db, ORDER, &[business, actor, Uuid::new_v4()], "42501").await;
    denied(db, LINE, &[business, target.open, product], "42501").await;
    denied(db, EVENT, &[business, target.open], "42501").await;
}

#[sqlx::test(migrations = "./migrations")]
async fn identity_audit_and_order_boundaries(admin: PgPool) {
    let pool = setup(&admin).await;
    let a = seed(&pool, A).await;
    let b = seed(&pool, B).await;
    let mut db = pool.acquire().await.unwrap();
    assert_hidden(&mut db).await;
    for table in ["users", "memberships"] {
        let count: i64 = sqlx::query_scalar(&format!("SELECT count(*) FROM {table}"))
            .fetch_one(&mut *db)
            .await
            .unwrap();
        assert_eq!(count, 0);
    }
    for (own, other) in [(a, b), (b, a)] {
        let mut tx = db.begin().await.unwrap();
        let business = own.store.business;
        context(&mut tx, own.store, own.store).await;
        for (table, column, expected) in [
            ("users", "id", own.actor),
            ("memberships", "business_id", business),
            ("products", "id", own.store.product),
            ("order_items", "order_id", own.order),
            ("outbox_events", "order_id", own.order),
        ] {
            let ids: Vec<Uuid> = sqlx::query_scalar(&format!("SELECT {column} FROM {table}"))
                .fetch_all(&mut *tx)
                .await
                .unwrap();
            assert_eq!(ids, [expected], "{table}");
        }
        let mut orders: Vec<Uuid> = sqlx::query_scalar("SELECT id FROM orders")
            .fetch_all(&mut *tx)
            .await
            .unwrap();
        orders.sort();
        let mut expected = [own.order, own.open];
        expected.sort();
        assert_eq!(orders, expected);
        denied(
            &mut tx,
            "INSERT INTO businesses(id,name) VALUES(gen_random_uuid(),'Private')",
            &[],
            "42501",
        )
        .await;
        // The login now has column grants. Outside manager scope RLS must hide every update target.
        assert_eq!(
            sqlx::query("UPDATE memberships SET role='owner'")
                .execute(&mut *tx)
                .await
                .unwrap()
                .rows_affected(),
            0
        );
        denied(&mut tx, "SELECT * FROM audit_events", &[], "42501").await;
        denied(
            &mut tx,
            AUDIT,
            &[business, other.actor, own.store.product],
            "42501",
        )
        .await;
        denied(
            &mut tx,
            AUDIT,
            &[business, own.actor, other.store.product],
            "23503",
        )
        .await;
        denied(
            &mut tx,
            ORDER,
            &[business, other.actor, Uuid::new_v4()],
            "42501",
        )
        .await;
        denied(
            &mut tx,
            LINE,
            &[business, own.open, other.store.product],
            "23503",
        )
        .await;
        denied(
            &mut tx,
            LINE,
            &[business, other.open, own.store.product],
            "42501",
        )
        .await;
        denied(&mut tx, EVENT, &[business, other.open], "42501").await;

        // A supplied business ID never changes the authenticated subject.
        context(&mut tx, own.store, other.store).await;
        assert_hidden(&mut tx).await;
        let actor: Uuid = sqlx::query_scalar("SELECT id FROM users")
            .fetch_one(&mut *tx)
            .await
            .unwrap();
        assert_eq!(actor, own.actor);
        assert_writes_denied(&mut tx, own.actor, other).await;
        tx.rollback().await.unwrap();
    }
    // Reuse the same connection after changes to previously valid memberships.
    for (owner, role, status) in [(a, "owner", "revoked"), (b, "employee", "active")] {
        let changed = sqlx::query("UPDATE memberships SET role=$1, status=$2 WHERE user_id=$3")
            .bind(role)
            .bind(status)
            .bind(owner.actor)
            .execute(&admin)
            .await
            .unwrap();
        assert_eq!(changed.rows_affected(), 1);
        let mut tx = db.begin().await.unwrap();
        context(&mut tx, owner.store, owner.store).await;
        assert_hidden(&mut tx).await;
        assert_writes_denied(&mut tx, owner.actor, owner).await;
        tx.rollback().await.unwrap();
    }
    drop(db);
    let totals: (i64,i64,i64,i64) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM audit_events),
        (SELECT count(*) FROM orders),(SELECT count(*) FROM order_items),(SELECT count(*) FROM outbox_events)"
    )
        .fetch_one(&admin).await.unwrap();
    assert_eq!(totals, (2, 4, 2, 2));
    pool.close().await;
}

// A dashboard user who owns one store and works for another must not inherit
// the other owner's financial privileges when opening the staff directory.
#[sqlx::test(migrations = "./migrations")]
async fn pooled_directory_does_not_confer_owner_rights(admin: PgPool) {
    let runtime = setup(&admin).await;
    let actor = Uuid::new_v4();
    let peer = Uuid::new_v4();
    let own = Uuid::new_v4();
    let job = Uuid::new_v4();
    for (id, subject, store) in [(actor, "primary", own), (peer, "peer", job)] {
        sqlx::query("INSERT INTO users(id,auth_provider,provider_subject) VALUES($1,'firebase-emulator',$2)").bind(id).bind(subject).execute(&admin).await.unwrap();
        sqlx::query("INSERT INTO businesses(id,name,created_by,creation_key) VALUES($1,'Shop',$2,gen_random_uuid())").bind(store).bind(id).execute(&admin).await.unwrap();
        sqlx::query("INSERT INTO products(id,business_id,name,slug,unit_price_minor,currency) VALUES(gen_random_uuid(),$1,'Cedar','cedar',900,'USD')").bind(store).execute(&admin).await.unwrap();
        sqlx::query("INSERT INTO agent_controls(business_id,mode) VALUES($1,'enabled')")
            .bind(store)
            .execute(&admin)
            .await
            .unwrap();
    }
    sqlx::query("INSERT INTO memberships(id,user_id,business_id,role,status) VALUES(gen_random_uuid(),$1,$2,'admin','active')").bind(actor).bind(job).execute(&admin).await.unwrap();
    let mut db = runtime.acquire().await.unwrap();
    for (store, role) in [
        (own, "owner"),
        (job, "admin"),
        (own, "owner"),
        (job, "revoked"),
    ] {
        if role == "revoked" {
            sqlx::query(
                "UPDATE memberships SET status='revoked' WHERE business_id=$1 AND user_id=$2",
            )
            .bind(job)
            .bind(actor)
            .execute(&admin)
            .await
            .unwrap();
        }
        let mut tx = db.begin().await.unwrap();
        let visible: i64 = sqlx::query_scalar("SELECT count(*) FROM products")
            .fetch_one(&mut *tx)
            .await
            .unwrap();
        assert_eq!(visible, 0);
        sqlx::query("SELECT set_config('app.subject','primary',true),set_config('app.provider','firebase-emulator',true),set_config('app.business_id',$1,true),set_config('app.staff_directory',$1,true),set_config('app.owner_directory',$1,true)").bind(store.to_string()).execute(&mut *tx).await.unwrap();
        let ids: Vec<Uuid> = sqlx::query_scalar("SELECT business_id FROM products")
            .fetch_all(&mut *tx)
            .await
            .unwrap();
        assert_eq!(
            ids,
            if role == "revoked" {
                vec![]
            } else {
                vec![store]
            }
        );
        let controls: Vec<Uuid> = sqlx::query_scalar("SELECT business_id FROM agent_controls")
            .fetch_all(&mut *tx)
            .await
            .unwrap();
        assert_eq!(controls, if role == "owner" { vec![own] } else { vec![] });
        let update = sqlx::query("UPDATE products SET unit_price_minor=950")
            .execute(&mut *tx)
            .await;
        match role {
            "owner" => {
                assert_eq!(update.unwrap().rows_affected(), 1);
                tx.commit().await.unwrap();
            }
            "admin" => {
                assert_eq!(
                    update
                        .unwrap_err()
                        .as_database_error()
                        .unwrap()
                        .code()
                        .as_deref(),
                    Some("42501")
                );
                tx.rollback().await.unwrap();
            }
            _ => {
                assert_eq!(update.unwrap().rows_affected(), 0);
                tx.rollback().await.unwrap();
            }
        }
    }
    let price: i32 =
        sqlx::query_scalar("SELECT unit_price_minor FROM products WHERE business_id=$1")
            .bind(job)
            .fetch_one(&admin)
            .await
            .unwrap();
    assert_eq!(price, 900);
}

#[sqlx::test(migrations = "./migrations")]
async fn connect_owner_and_signed_event_scopes_do_not_leak(admin: PgPool) {
    let pool = setup(&admin).await;
    let mut db = pool.acquire().await.unwrap();
    let mut tx = db.begin().await.unwrap();
    context(&mut tx, A, A).await;
    sqlx::query("INSERT INTO stripe_accounts(business_id,provider_account_id,request_id) VALUES ($1,'acct_A',gen_random_uuid())")
        .bind(A.business).execute(&mut *tx).await.unwrap();
    assert_eq!(
        sqlx::query("UPDATE stripe_accounts SET state='ready'")
            .execute(&mut *tx)
            .await
            .unwrap()
            .rows_affected(),
        0
    );
    tx.commit().await.unwrap();
    for (actor, scope, count) in [(B, A, 0_i64), (B, B, 0), (A, B, 0), (A, A, 1)] {
        let mut tx = db.begin().await.unwrap();
        context(&mut tx, actor, scope).await;
        assert_eq!(
            sqlx::query_scalar::<_, i64>("SELECT count(*) FROM stripe_accounts")
                .fetch_one(&mut *tx)
                .await
                .unwrap(),
            count
        );
        tx.commit().await.unwrap();
    }
    let mut tx = db.begin().await.unwrap();
    sqlx::query("SELECT set_config('app.stripe_account','acct_A',true)")
        .execute(&mut *tx)
        .await
        .unwrap();
    assert_eq!(
        sqlx::query("UPDATE stripe_accounts SET state='restricted'")
            .execute(&mut *tx)
            .await
            .unwrap()
            .rows_affected(),
        1
    );
    tx.commit().await.unwrap();
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM stripe_accounts")
            .fetch_one(&mut *db)
            .await
            .unwrap(),
        0
    );
}
