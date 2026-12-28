// A refund is keyed by the owner's observed balance. A stale tab cannot start
// another refund. Keep the same provider keys across process or network loss.
use super::{
    repository as repo,
    service::{db, unavailable, Quote},
    Refund,
};
use crate::{
    connect::provider::{invoke, sandbox},
    error::{error, ApiError, ApiResult},
    tenancy::Context,
};
use axum::http::StatusCode;
use serde_json::Value;
use sqlx::PgPool;

fn conflict() -> ApiError {
    error(
        StatusCode::CONFLICT,
        "CONFLICT",
        "Refresh the order and check the refundable balance or pending request.",
    )
}
fn credit_target(fee: i32, total: i32, returned: i32) -> i32 {
    let total = i64::from(total);
    fee - ((i64::from(fee) * (total - i64::from(returned)) + total / 2) / total) as i32
}
pub(super) async fn fee_plan(
    q: &Quote,
    intent: &str,
    amount: i32,
) -> ApiResult<(Option<String>, i32)> {
    if q.fee == 0 {
        return Ok((None, 0));
    }
    let pi = sandbox(
        &[],
        &[
            "get",
            &format!("/v1/payment_intents/{intent}"),
            "--stripe-account",
            &q.account,
            "-e",
            "latest_charge",
        ],
    )
    .await
    .ok_or_else(unavailable)?;
    let charge = &pi["latest_charge"];
    let id = charge["application_fee"]
        .as_str()
        .filter(|s| {
            s.starts_with("fee_") && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
        })
        .ok_or_else(unavailable)?;
    if pi["id"] != intent
        || charge["payment_intent"] != intent
        || charge["amount_refunded"] != q.refunded
        || charge["amount_captured"] != q.total()
    {
        return Err(conflict());
    }
    let fee = sandbox(&[], &["get", &format!("/v1/application_fees/{id}")])
        .await
        .ok_or_else(unavailable)?;
    if fee["id"] != id
        || fee["account"] != q.account
        || fee["charge"] != charge["id"]
        || fee["currency"] != "usd"
        || fee["amount"] != q.fee
    {
        return Err(unavailable());
    }
    let already = fee["amount_refunded"]
        .as_i64()
        .filter(|n| (0..=i64::from(q.fee)).contains(n))
        .ok_or_else(unavailable)? as i32;
    Ok((
        Some(id.to_owned()),
        (credit_target(q.fee, q.total(), q.refunded + amount) - already).max(0),
    ))
}
async fn submit(
    r: &Refund,
    q: &Quote,
    intent: &str,
    p: &repo::Reservation,
) -> ApiResult<(String, Option<String>)> {
    let key = format!("oem-refund-{}-{}", r.order_id, r.prior);
    // Refund objects can omit livemode. Only use a previously verified sandbox intent.
    let v = invoke(
        &[],
        &[
            "post",
            "/v1/refunds",
            "--stripe-account",
            &q.account,
            "-i",
            &key,
            "-d",
            &format!("payment_intent={intent}"),
            "-d",
            &format!("amount={}", r.amount),
        ],
    )
    .await
    .ok_or_else(unavailable)?;
    if v["livemode"] == true
        || v["object"] != "refund"
        || v["status"] != "succeeded"
        || v["payment_intent"] != intent
        || v["amount"] != r.amount
        || v["currency"] != "usd"
    {
        return Err(unavailable());
    }
    let id = v["id"]
        .as_str()
        .filter(|s| s.starts_with("re_"))
        .ok_or_else(unavailable)?
        .to_owned();
    if p.fee_credit == 0 {
        return Ok((id, None));
    }
    let fee = p.fee_id.as_deref().ok_or_else(unavailable)?;
    Ok((id, Some(credit(fee, &key, p.fee_credit).await?)))
}
pub(super) async fn credit(fee: &str, key: &str, cents: i32) -> ApiResult<String> {
    crate::controls::allow(crate::controls::Action::Refund).await?;
    let f = invoke(
        &[],
        &[
            "post",
            &format!("/v1/application_fees/{fee}/refunds"),
            "-i",
            &format!("{key}-fee"),
            "-d",
            &format!("amount={}", cents),
        ],
    )
    .await
    .ok_or_else(unavailable)?;
    if f["livemode"] == true
        || f["object"] != "fee_refund"
        || f["fee"] != fee
        || f["amount"] != cents
        || f["currency"] != "usd"
    {
        return Err(unavailable());
    }
    f["id"]
        .as_str()
        .filter(|s| s.starts_with("fr_"))
        .map(String::from)
        .ok_or_else(unavailable)
}
pub(super) async fn issue(pool: &PgPool, c: &Context, r: Refund) -> ApiResult<Value> {
    if r.amount <= 0 || r.prior < 0 {
        return Err(conflict());
    }
    loop {
        let mut tx = repo::owner(pool, c)
            .await
            .map_err(db)?
            .ok_or_else(|| error(StatusCode::FORBIDDEN, "FORBIDDEN", "Owner required."))?;
        repo::lock_payment(&mut tx, r.order_id).await.map_err(db)?;
        let q = repo::load(&mut tx, r.order_id)
            .await
            .map_err(db)?
            .filter(|q| q.paid)
            .ok_or_else(conflict)?;
        if repo::disputed(&mut tx, r.order_id).await.map_err(db)? {
            return Err(conflict());
        }
        let intent = repo::intent(&mut tx, r.order_id).await.map_err(db)?;
        let Some(p) = repo::reservation(&mut tx, &r).await.map_err(db)? else {
            if q.refunded != r.prior || r.amount > q.total() - r.prior {
                return Err(conflict());
            }
            crate::controls::allow(crate::controls::Action::Refund).await?;
            if q.shipped.is_none()
                || r.units < 0
                || r.units > q.quantity - q.restocked
                || (r.units > 0 && q.shipped == Some(true))
            {
                return Err(conflict());
            }
            let eligible =
                q.fee > 0 && repo::within_window(&mut tx, r.order_id).await.map_err(db)?;
            if r.expect_credit.is_some_and(|expected| expected != eligible) {
                return Err(conflict());
            }
            let (fee, credit) = if eligible {
                fee_plan(&q, &intent, r.amount).await?
            } else {
                (None, 0)
            };
            repo::reserve_refund(&mut tx, &r, fee, credit)
                .await
                .map_err(db)?;
            tx.commit().await.map_err(db)?;
            continue;
        };
        if p.prior != r.prior || p.amount != r.amount || p.units != r.units {
            return Err(conflict());
        }
        if p.done {
            return Ok(q.view(""));
        }
        if !p.fresh {
            return Err(conflict());
        }
        crate::controls::allow(crate::controls::Action::Refund).await?;
        let (id, fee) = submit(&r, &q, &intent, &p).await?;
        repo::finish_refund(&mut tx, &r, &id, fee.as_deref(), &q.account)
            .await
            .map_err(db)?;
        if r.units > 0 && q.restocked < q.quantity {
            repo::inventory(&mut tx, r.order_id, false, q.restocked + r.units)
                .await
                .map_err(db)?;
        }
        if !repo::entry(
            &mut tx,
            r.order_id,
            &intent,
            "refund",
            &id,
            -r.amount,
            &format!("owner-{id}"),
        )
        .await
        .map_err(db)?
            || repo::balance(&mut tx, r.order_id).await.map_err(db)? < 0
        {
            return Err(unavailable());
        }
        let result = repo::load(&mut tx, r.order_id)
            .await
            .map_err(db)?
            .ok_or_else(unavailable)?;
        tx.commit().await.map_err(db)?;
        return Ok(result.view(""));
    }
}
#[test]
fn cumulative_rounding() {
    assert_eq!(
        [2500, 5000, 10000].map(|n| credit_target(10, 10000, n)),
        [2, 5, 10]
    );
    assert_eq!(credit_target(0, 10000, 10000), 0);
}
