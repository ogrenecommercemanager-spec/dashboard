// Trusted local command. Provider identifiers come from the lab manifest,
// never from a merchant HTTP request.
use super::{replay, repository as repo, service};
use crate::connect::provider::invoke;
use serde_json::{json, Value};
use sqlx::PgPool;

fn identifier(id: &str, prefix: &str) -> bool {
    id.starts_with(prefix)
        && id.len() > prefix.len()
        && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}
pub async fn run(pool: &PgPool) -> Result<Value, Box<dyn std::error::Error>> {
    let account = std::env::var("OEM_RECONCILE_ACCOUNT").unwrap_or_default();
    let customer = std::env::var("OEM_RECONCILE_CUSTOMER").unwrap_or_default();
    let full = std::env::var("OEM_FULL").as_deref() == Ok("1");
    if account.is_empty() && customer.is_empty() {
        return Err("Missing reconciliation scope".into());
    }
    let mut alerts = Vec::new();
    let mut repaired = 0;
    if !account.is_empty() {
        if !identifier(&account, "acct_") {
            return Err("Invalid scope".into());
        }
        repaired += orders(
            pool,
            &account,
            full,
            std::env::var_os("OEM_EXPIRY_ONLY").is_some(),
            &service::Stripe,
            &mut alerts,
        )
        .await?;
    }
    if !customer.is_empty() && std::env::var_os("OEM_EXPIRY_ONLY").is_none() {
        if !identifier(&customer, "cus_") {
            return Err("Invalid customer".into());
        }
        let mut after = String::new();
        loop {
            let param = format!("customer={customer}");
            let cursor = format!("starting_after={after}");
            let mut args = vec![
                "get",
                "/v1/invoices",
                "-d",
                &param,
                "-d",
                "status=paid",
                "-d",
                "limit=100",
            ];
            if !after.is_empty() {
                args.extend(["-d", &cursor])
            }
            let list = invoke(&[], &args).await.ok_or("Invoice list unavailable")?;
            if list["object"] != "list" {
                return Err("Invalid listing".into());
            }
            let rows = list["data"].as_array().ok_or("Missing invoice data")?;
            for row in rows {
                let id = row["id"]
                    .as_str()
                    .filter(|s| identifier(s, "in_"))
                    .ok_or("Invalid invoice")?;
                if row["livemode"] != false
                    || row["customer"] != customer
                    || row["status"] != "paid"
                {
                    alerts.push("invoice-scope".into());
                    continue;
                }
                if row["amount_paid"] == 0 {
                    continue;
                }
                let (seen, mut suspended) = repo::invoice_state(pool, &customer, id).await?;
                if !seen {
                    let event = json!({"id":format!("evt_recovery{id}"),"object":"event","type":"invoice.paid","livemode":false,"data":{"object":row}});
                    let result = replay::invoice(pool, &event).await;
                    let state = repo::invoice_state(pool, &customer, id).await?;
                    if result.is_err() || !state.0 {
                        alerts.push(format!("invoice:{id}"));
                        continue;
                    }
                    repaired += 1;
                    suspended = state.1;
                }
                if suspended {
                    alerts.push("paid-suspended".into())
                }
            }
            if !full || list["has_more"] == false {
                break;
            }
            let next = rows
                .last()
                .and_then(|r| r["id"].as_str())
                .ok_or("Invalid cursor")?;
            if next == after {
                return Err("Repeated cursor".into());
            }
            after = next.to_string();
        }
    }
    alerts.sort();
    alerts.dedup();
    Ok(json!({"repairs":repaired,"critical":alerts}))
}

pub(super) async fn orders(
    pool: &PgPool,
    account: &str,
    full: bool,
    expiry_only: bool,
    provider: &impl service::Sessions,
    alerts: &mut Vec<String>,
) -> sqlx::Result<i32> {
    let mut repaired = 0;
    for q in repo::candidates(pool, account, full).await? {
        if expiry_only && (q.paid || q.fresh) {
            continue;
        }
        if !q.paid {
            if q.session_id.is_none() {
                alerts.push(format!("unbound:{}", q.order_id));
                continue;
            }
            let Ok(s) = service::recover_session(pool, &q, provider).await else {
                alerts.push(format!("unverified:{}", q.order_id));
                continue;
            };
            if s["status"] == "open" || s["status"] == "expired" {
                continue;
            }
            let event = json!({"id":format!("evt_recovery{}",q.order_id.simple()),"object":"event","type":"checkout.session.completed","account":account,"livemode":false,"data":{"object":s}});
            // Replay needs its own transaction. Do not pin a second pooled
            // connection while waiting for it.
            let recorded = replay::purchase(pool, &event).await.is_ok();
            let mut tx = repo::scoped(pool, account).await?;
            if !recorded
                || !repo::load(&mut tx, q.order_id)
                    .await?
                    .is_some_and(|r| r.paid)
            {
                alerts.push(format!("unconfirmed:{}", q.order_id));
                continue;
            }
            repaired += 1;
        }
        if repo::queue(pool, account, q.order_id).await? {
            repaired += 1
        }
    }
    Ok(repaired)
}
