use super::{repository as repo, Consent};
use crate::{
    connect::provider::sandbox,
    error::{error, ApiError, ApiResult},
    tenancy::Context,
};
use axum::http::StatusCode;
use serde_json::{json, Value};
use sqlx::PgPool;

fn unavailable() -> ApiError {
    error(
        StatusCode::SERVICE_UNAVAILABLE,
        "UNAVAILABLE",
        "Could not confirm the sandbox subscription. Refresh billing before retrying.",
    )
}
fn db(_: sqlx::Error) -> ApiError {
    unavailable()
}
fn conflict() -> ApiError {
    error(
        StatusCode::CONFLICT,
        "CONFLICT",
        "Review the saved card, trial deadline and accepted plan before scheduling.",
    )
}
fn valid_price(v: &Value, price: &str, cents: i32) -> bool {
    v["object"] == "price"
        && v["id"] == price
        && v["active"] == true
        && v["currency"] == "usd"
        && v["unit_amount"] == cents
        && v["recurring"]["interval"] == "month"
        && v["recurring"]["interval_count"] == 1
        && v["recurring"]["usage_type"] == "licensed"
        && v["billing_scheme"] == "per_unit"
}
async fn price(cents: i32) -> ApiResult<String> {
    let price = std::env::var("OEM_SANDBOX_MONTHLY_PRICE").map_err(|_| unavailable())?;
    if !price.starts_with("price_") || !price[6..].bytes().all(|b| b.is_ascii_alphanumeric()) {
        return Err(unavailable());
    }
    let v = sandbox(&[], &["get", &format!("/v1/prices/{price}")])
        .await
        .ok_or_else(unavailable)?;
    if !valid_price(&v, &price, cents) {
        return Err(unavailable());
    }
    Ok(price)
}
async fn activate(m: &repo::Monthly) -> ApiResult<String> {
    let customer = m.customer.as_deref().ok_or_else(conflict)?;
    let method = m.method.as_deref().ok_or_else(conflict)?;
    let price = m.price.as_deref().ok_or_else(conflict)?;
    let key = format!("oem-monthly-{}", m.request.ok_or_else(conflict)?);
    let v = sandbox(
        &[],
        &[
            "post",
            "/v1/subscriptions",
            "-i",
            &key,
            "-d",
            &format!("customer={customer}"),
            "-d",
            &format!("items[0][price]={price}"),
            "-d",
            &format!("default_payment_method={method}"),
            "-d",
            &format!("trial_end={}", m.due),
            "-d",
            "collection_method=charge_automatically",
            "-d",
            "payment_behavior=error_if_incomplete",
        ],
    )
    .await
    .ok_or_else(unavailable)?;
    let items = v["items"]["data"].as_array().ok_or_else(unavailable)?;
    if v["object"] != "subscription"
        || v["customer"] != customer
        || v["default_payment_method"] != method
        || v["status"] != "trialing"
        || v["trial_end"] != m.due
        || items.len() != 1
        || items[0]["quantity"] != 1
        || !valid_price(&items[0]["price"], price, m.cents)
    {
        return Err(unavailable());
    }
    v["id"]
        .as_str()
        .filter(|s| s.starts_with("sub_"))
        .map(String::from)
        .ok_or_else(unavailable)
}
pub(super) async fn review(
    pool: &PgPool,
    c: Context,
    consent: Option<Consent>,
) -> ApiResult<Value> {
    let mut tx = repo::begin(pool, &c).await.map_err(db)?;
    let owner = |side: Option<(String, bool)>| {
        if matches!(side,Some((side,_)) if side=="owner") {
            Ok(())
        } else {
            Err(error(StatusCode::FORBIDDEN, "FORBIDDEN", "Owner required."))
        }
    };
    owner(repo::access(&mut tx, &c).await.map_err(db)?)?;
    let free = repo::exempt(&mut tx, c.business).await.map_err(db)?;
    let mut m = repo::monthly(&mut tx, c.business).await.map_err(db)?;
    let mut state = if free {
        "free"
    } else if m.cents == 0 {
        "not_required"
    } else if m.confirmed {
        "scheduled"
    } else if m.request.is_some() {
        "pending"
    } else if m.due == 0 {
        "unpublished"
    } else if !m.future {
        "expired"
    } else if m.method.is_none() {
        "needs_card"
    } else {
        "ready"
    };
    if let Some(input) = consent {
        let r = repo::state(&mut tx, c.business).await.map_err(db)?;
        let trial = repo::trial(&mut tx, c.business).await.map_err(db)?;
        if input.revision != r.revision
            || input.trial_revision != trial.revision
            || !matches!(state, "scheduled" | "pending" | "ready")
        {
            return Err(conflict());
        }
        if state != "scheduled" {
            crate::controls::allow(crate::controls::Action::Enrollment).await?;
        }
        if state == "ready" {
            let price = price(m.cents).await?;
            repo::reserve_monthly(&mut tx, &c, &m, &price)
                .await
                .map_err(db)?;
            // Persist the idempotency key before contacting the subscription endpoint.
            tx.commit().await.map_err(db)?;
            tx = repo::begin(pool, &c).await.map_err(db)?;
            owner(repo::access(&mut tx, &c).await.map_err(db)?)?;
            if repo::exempt(&mut tx, c.business).await.map_err(db)? {
                return Err(conflict());
            }
            m = repo::monthly(&mut tx, c.business).await.map_err(db)?;
        }
        if !m.confirmed {
            if !m.retryable || !m.future {
                return Err(conflict());
            }
            let sub = activate(&m).await?;
            repo::confirm_monthly(&mut tx, c.business, &sub)
                .await
                .map_err(db)?;
        }
        state = "scheduled";
    }
    let next = if m.due > 0 && m.cents > 0 && !free {
        repo::next_due(&mut tx, c.business, m.due)
            .await
            .map_err(db)?
    } else {
        String::new()
    };
    let access = repo::billing_notice(&mut tx, c.business)
        .await
        .map_err(db)?;
    let invoices = repo::receipts(&mut tx, c.business).await.map_err(db)?;
    tx.commit().await.map_err(db)?;
    Ok(
        json!({"access":access,"state":state,"monthly_cents":if free{0}else{m.cents},"next_due":next,"invoices":invoices}),
    )
}
