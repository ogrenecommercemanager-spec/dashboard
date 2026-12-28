use super::{repository as repo, Command};
use crate::{
    error::{error, ApiError, ApiResult},
    tenancy::Context,
};
use axum::http::StatusCode;
use serde_json::{json, Value};
use sqlx::PgPool;

fn db(_: sqlx::Error) -> ApiError {
    error(
        StatusCode::SERVICE_UNAVAILABLE,
        "UNAVAILABLE",
        "Pricing unavailable.",
    )
}
fn valid(r: &repo::Review, side: &str, commerce: bool, cmd: &Command) -> bool {
    if cmd.revision != r.revision {
        return false;
    }
    let reply = !r.plan.is_empty() && r.side != side && !r.same_actor;
    let eligible = cmd.plan == "monthly"
        || (!r.active.is_empty() && cmd.plan == "cancelled")
        || (commerce
            && (matches!(cmd.plan.as_str(), "sales" | "hybrid")
                || (!r.active.is_empty() && matches!(cmd.plan.as_str(), "info" | "promo"))));
    match cmd.action.as_str() {
        "request" => {
            side == "owner"
                && r.plan.is_empty()
                && eligible
                && !matches!(cmd.plan.as_str(), "hybrid" | "promo")
                && cmd.plan != r.active
        }
        "counter" => reply && eligible && cmd.plan != r.plan && cmd.plan != r.active,
        "accept" => reply && eligible && cmd.plan == r.plan,
        "decline" => reply && cmd.plan == r.plan,
        _ => false,
    }
}
pub(super) async fn review(
    pool: &PgPool,
    c: Context,
    command: Option<Command>,
) -> ApiResult<Value> {
    let mut tx = repo::begin(pool, &c).await.map_err(db)?;
    let (side, commerce) = repo::access(&mut tx, &c)
        .await
        .map_err(db)?
        .ok_or_else(|| {
            error(
                StatusCode::FORBIDDEN,
                "FORBIDDEN",
                "Pricing access required.",
            )
        })?;
    let mut r = repo::state(&mut tx, c.business).await.map_err(db)?;
    let free = repo::exempt(&mut tx, c.business).await.map_err(db)?;
    let scheduled = repo::scheduled(&mut tx, c.business).await.map_err(db)?;
    if let Some(cmd) = command {
        if free
            || r.active == "cancelled"
            || !valid(&r, &side, commerce, &cmd)
            || (cmd.action == "accept"
                && !compatible(&mut tx, c.business, &r, &cmd, scheduled).await?)
        {
            return Err(error(
                StatusCode::CONFLICT,
                "CONFLICT",
                "Review the latest proposal and eligible terms.",
            ));
        }
        repo::append(&mut tx, &c, &side, &cmd).await.map_err(db)?;
        r = repo::state(&mut tx, c.business).await.map_err(db)?;
    }
    let trial = repo::trial(&mut tx, c.business).await.map_err(db)?;
    let issue = repo::issue(&mut tx, c.business).await.map_err(db)?;
    let can_transfer = repo::can_transfer(&mut tx, c.business).await.map_err(db)?;
    let promo_end = repo::promo_end(&mut tx, c.business).await.map_err(db)?;
    tx.commit().await.map_err(db)?;
    Ok(
        json!({"payment_issue":issue,"can_transfer":can_transfer,"promo_end":promo_end,"permanent_free":free,"scheduled":scheduled,"trial_revision":trial.revision,"trial_end":trial.end,"trial_active":trial.active,"revision":r.revision,"side":side,"commerce":commerce,"active":r.active,"pending":r.plan,"proposer":r.side}),
    )
}

pub(super) async fn extend(pool: &PgPool, c: Context, input: super::Extension) -> ApiResult<Value> {
    let mut tx = repo::begin(pool, &c).await.map_err(db)?;
    if !matches!(repo::access(&mut tx,&c).await.map_err(db)?,Some((side,_)) if side=="operator") {
        return Err(error(
            StatusCode::FORBIDDEN,
            "FORBIDDEN",
            "Assigned OEM reviewer required.",
        ));
    }
    if !(1..=365).contains(&input.days) {
        return Err(error(
            StatusCode::BAD_REQUEST,
            "INVALID_INPUT",
            "Choose 1 to 365 whole days.",
        ));
    }
    let current = repo::trial(&mut tx, c.business).await.map_err(db)?;
    if repo::scheduled(&mut tx, c.business).await.map_err(db)?
        || !current.active
        || current.revision != input.revision
        || !repo::extend(&mut tx, &c, input).await.map_err(db)?
    {
        return Err(error(
            StatusCode::CONFLICT,
            "CONFLICT",
            "Refresh the active trial.",
        ));
    }
    let trial = repo::trial(&mut tx, c.business).await.map_err(db)?;
    tx.commit().await.map_err(db)?;
    Ok(json!({"revision":trial.revision,"end":trial.end}))
}

// Keep the original schedule for late invoices. Do not silently replace it or
// promise cancellation until the provider has stopped recurring collection.
async fn compatible(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    id: uuid::Uuid,
    r: &repo::Review,
    cmd: &Command,
    scheduled: bool,
) -> ApiResult<bool> {
    let monthly = |s: &str| matches!(s, "monthly" | "hybrid" | "info");
    if !scheduled {
        let trial = repo::trial(tx, id).await.map_err(db)?;
        return Ok(!monthly(&cmd.plan)
            || monthly(&r.active)
            || trial.revision == 0
            || trial.active);
    }
    let Some(sub) = repo::subscription(tx, id).await.map_err(db)? else {
        return Ok(false);
    };
    if !monthly(&r.active) {
        return Ok(!monthly(&cmd.plan));
    }
    let result =
        crate::connect::provider::sandbox(&[], &["get", &format!("/v1/subscriptions/{sub}")]).await;
    Ok(result.is_some_and(|v| {
        v["id"] == sub
            && v["object"] == "subscription"
            && if monthly(&cmd.plan) {
                matches!(v["status"].as_str(), Some("active" | "trialing"))
                    && v["cancel_at_period_end"] == false
                    && v["cancel_at"].is_null()
            } else {
                v["status"] == "canceled"
            }
    }))
}

pub(super) async fn statement(pool: &PgPool, c: Context, p: super::Period) -> ApiResult<Value> {
    if !(2000..=9998).contains(&p.year) || !(1..=12).contains(&p.month) {
        return Err(error(
            StatusCode::BAD_REQUEST,
            "INVALID_INPUT",
            "Choose a valid UTC month.",
        ));
    }
    let mut tx = repo::begin(pool, &c).await.map_err(db)?;
    let (side, _) = repo::access(&mut tx, &c)
        .await
        .map_err(db)?
        .ok_or_else(|| {
            error(
                StatusCode::FORBIDDEN,
                "FORBIDDEN",
                "Statement access required.",
            )
        })?;
    let t = repo::totals(&mut tx, c.business, &p).await.map_err(db)?;
    // Decimal strings in cents avoid the generated Int32 limit on multi-order totals.
    let amount = |n: Option<i64>| n.map(|v| v.to_string()).unwrap_or_default();
    let net_fees = t.fees - t.credits;
    let billed = net_fees + t.subscriptions - t.transfers;
    let operator_cost = t.oem_cost.filter(|_| side == "operator");
    Ok(
        json!({"period":format!("{:04}-{:02}",p.year,p.month),"side":side,
 "sales":t.sales.to_string(),"refunds":t.refunds.to_string(),"fees":t.fees.to_string(),
 "losses":t.losses.to_string(),"transfers":t.transfers.to_string(),"credits":t.credits.to_string(),"subscriptions":t.subscriptions.to_string(),
 "merchant_cost":amount(t.merchant_cost),"oem_cost":amount(operator_cost),
 "proceeds":amount(t.merchant_cost.map(|cost|t.sales-t.refunds-t.losses-billed-cost)),
 "earnings":amount(operator_cost.map(|cost|billed-cost)),"needs_review":t.unresolved}),
    )
}
