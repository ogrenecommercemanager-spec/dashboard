use super::{
    refund,
    replay::id,
    repository as repo,
    service::{db, unavailable},
};
use crate::{connect::provider::sandbox, error::ApiResult};
use serde_json::Value;
use sqlx::PgPool;

pub(super) async fn record(
    pool: &PgPool,
    account: &str,
    event: &str,
    kind: &str,
    obj: &Value,
) -> ApiResult<()> {
    let mut tx = repo::scoped(pool, account).await.map_err(db)?;
    if kind == "account.application.deauthorized" {
        repo::exception(&mut tx, account, event, "disconnect", None, 0, (None, 0))
            .await
            .map_err(db)?;
        return tx.commit().await.map_err(db);
    }
    let payout = kind == "payout.failed";
    let reference = id(&obj["id"], if payout { "po_" } else { "dp_" }).ok_or_else(unavailable)?;
    let path = if payout { "payouts" } else { "disputes" };
    let v = sandbox(
        &[],
        &[
            "get",
            &format!("/v1/{path}/{reference}"),
            "--stripe-account",
            account,
        ],
    )
    .await
    .ok_or_else(unavailable)?;
    if v["id"] != reference {
        return Err(unavailable());
    }
    if payout {
        if v["object"] != "payout" || v["status"] != "failed" {
            return Err(unavailable());
        }
        let reason = if v["failure_code"] == "insufficient_funds" {
            "funds"
        } else {
            "payout"
        };
        repo::exception(&mut tx, account, reference, reason, None, 0, (None, 0))
            .await
            .map_err(db)?;
        return tx.commit().await.map_err(db);
    }
    if v["object"] != "dispute" || v["currency"] != "usd" {
        return Err(unavailable());
    }
    let intent = id(&v["payment_intent"], "pi_").ok_or_else(unavailable)?;
    let order = repo::mapped_order(pool, account, intent)
        .await
        .map_err(db)?
        .ok_or_else(unavailable)?;
    repo::lock_payment(&mut tx, order).await.map_err(db)?;
    let q = repo::load(&mut tx, order)
        .await
        .map_err(db)?
        .ok_or_else(unavailable)?;
    let state = match v["status"].as_str() {
        Some("lost") => "lost",
        Some("won") => "won",
        Some("needs_response" | "under_review") => "open",
        _ => return Err(unavailable()),
    };
    let amount = v["amount"]
        .as_i64()
        .filter(|n| *n > 0 && *n <= i64::from(q.total()))
        .ok_or_else(unavailable)? as i32;
    let plan = if state == "lost" {
        let (prior, pending) = repo::remaining(&mut tx, order, reference)
            .await
            .map_err(db)?;
        if pending || prior + i64::from(amount) > i64::from(q.total() - q.refunded) {
            return Err(unavailable());
        }
        refund::fee_plan(&q, intent, amount + prior as i32).await?
    } else {
        (None, 0)
    };
    repo::exception(
        &mut tx,
        account,
        reference,
        state,
        Some(order),
        amount,
        plan,
    )
    .await
    .map_err(db)?;
    tx.commit().await.map_err(db)?;
    if state == "lost" {
        let mut tx = repo::scoped(pool, account).await.map_err(db)?;
        repo::lock_payment(&mut tx, order).await.map_err(db)?;
        if let Some((fee, credit, fresh)) = repo::pending_credit(&mut tx, account, reference)
            .await
            .map_err(db)?
        {
            if !fresh {
                return Err(unavailable());
            }
            let returned =
                refund::credit(&fee, &format!("oem-dispute-{reference}"), credit).await?;
            repo::credited(&mut tx, account, reference, &returned)
                .await
                .map_err(db)?;
            tx.commit().await.map_err(db)?;
        }
    }
    Ok(())
}
