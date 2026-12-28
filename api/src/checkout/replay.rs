// The signed snapshot identifies a resource. Mutable financial state is read
// from the provider before taking the per-order transaction lock.
use super::{
    repository as repo,
    service::{db, matches, session, unavailable},
};
use crate::{connect::provider::sandbox, error::ApiResult};
use serde_json::Value;
use sqlx::PgPool;
use uuid::Uuid;

pub(super) fn id<'a>(value: &'a Value, prefix: &str) -> Option<&'a str> {
    value.as_str().filter(|s| {
        s.strip_prefix(prefix).is_some_and(|tail| {
            !tail.is_empty() && tail.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
        })
    })
}
fn envelope(event: &Value) -> Option<(&str, &str, &Value)> {
    if event["object"] != "event" || event["livemode"] != false {
        return None;
    }
    Some((
        id(&event["id"], "evt_")?,
        event["type"].as_str()?,
        &event["data"]["object"],
    ))
}
fn cents(v: &Value) -> ApiResult<i32> {
    v.as_i64()
        .and_then(|v| i32::try_from(v).ok())
        .filter(|n| *n > 0)
        .ok_or_else(unavailable)
}
pub(super) async fn invoice(pool: &PgPool, event: &Value) -> ApiResult<()> {
    let Some((key, kind, object)) = envelope(event) else {
        return Ok(());
    };
    if !kind.starts_with("invoice.") || object["object"] != "invoice" || !event["account"].is_null()
    {
        return Ok(());
    }
    let (Some(invoice), Some(customer)) =
        (id(&object["id"], "in_"), id(&object["customer"], "cus_"))
    else {
        return Ok(());
    };
    let current = sandbox(&[], &["get", &format!("/v1/invoices/{invoice}")])
        .await
        .ok_or_else(unavailable)?;
    if current["object"] != "invoice"
        || current["id"] != invoice
        || current["customer"] != customer
        || current["currency"] != "usd"
    {
        return Err(unavailable());
    }
    let failed = kind == "invoice.payment_failed"
        && current["status"] == "open"
        && current["attempted"] == true
        && current["amount_paid"] == 0;
    if !failed && (current["status"] != "paid" || current["amount_paid"] == 0) {
        return Ok(());
    }
    let subscription = current["parent"]["subscription_details"]["subscription"]
        .as_str()
        .or_else(|| current["subscription"].as_str());
    let receipt = repo::Invoice {
        customer,
        id: invoice,
        failed,
        amount: cents(
            &current[if failed {
                "amount_remaining"
            } else {
                "amount_paid"
            }],
        )?,
        event: key,
        subscription,
        period: current["lines"]["data"][0]["period"]["start"].as_i64(),
        paid_at: current["status_transitions"]["paid_at"].as_i64(),
    };
    if !repo::invoice(pool, receipt).await.map_err(db)? {
        return Err(unavailable());
    }
    Ok(())
}

struct Payment<'a> {
    account: &'a str,
    order: Uuid,
    intent: &'a str,
    event: &'a str,
}
impl Payment<'_> {
    async fn record(&self, pool: &PgPool, s: &Value, refunds: &[(String, i32)]) -> ApiResult<()> {
        let mut tx = repo::scoped(pool, self.account).await.map_err(db)?;
        repo::lock_payment(&mut tx, self.order).await.map_err(db)?;
        let Some(q) = repo::load(&mut tx, self.order).await.map_err(db)? else {
            return Ok(());
        };
        if !matches(&q, s)
            || q.account != self.account
            || s["status"] != "complete"
            || s["payment_status"] != "paid"
            || s["payment_intent"] != self.intent
        {
            return Ok(());
        }
        let sid = q.session_id.as_ref().ok_or_else(unavailable)?;
        if s["id"] != *sid {
            return Ok(());
        }
        if q.released {
            // A contradictory completion needs reconciliation. Never reclaim
            // a unit already made available to a different buyer.
            tracing::error!("payment completion after confirmed release");
            return Err(unavailable());
        }
        if !q.paid {
            repo::paid(&mut tx, self.order, self.intent, self.event)
                .await
                .map_err(db)?;
            if let Some(email) = s["customer_details"]["email"]
                .as_str()
                .filter(|address| crate::notifications::email::local_address(address))
            {
                repo::capture_contact(&mut tx, self.order, email)
                    .await
                    .map_err(db)?;
            }
        }
        if !repo::entry(
            &mut tx,
            self.order,
            self.intent,
            "capture",
            self.intent,
            q.total(),
            self.event,
        )
        .await
        .map_err(db)?
        {
            return Err(unavailable());
        }
        for (refund, amount) in refunds {
            if !repo::entry(
                &mut tx,
                self.order,
                self.intent,
                "refund",
                refund,
                -*amount,
                self.event,
            )
            .await
            .map_err(db)?
            {
                return Err(unavailable());
            }
        }
        if repo::balance(&mut tx, self.order).await.map_err(db)? < 0 {
            return Err(unavailable());
        }
        tx.commit().await.map_err(db)
    }
}

pub(super) async fn purchase(pool: &PgPool, event: &Value) -> ApiResult<()> {
    let (Some((key, kind, obj)), Some(account)) = (envelope(event), id(&event["account"], "acct_"))
    else {
        return Ok(());
    };
    if kind.starts_with("charge.dispute.")
        || matches!(kind, "payout.failed" | "account.application.deauthorized")
    {
        return super::exceptions::record(pool, account, key, kind, obj).await;
    }
    if kind == "checkout.session.completed" {
        if let (Some(order), Some(intent)) = (
            obj["client_reference_id"]
                .as_str()
                .and_then(|s| Uuid::parse_str(s).ok()),
            id(&obj["payment_intent"], "pi_"),
        ) {
            Payment {
                account,
                order,
                intent,
                event: key,
            }
            .record(pool, obj, &[])
            .await?;
        }
        return Ok(());
    }
    let charge = match (kind, obj["object"].as_str()) {
        (
            "charge.succeeded" | "charge.refunded" | "charge.updated" | "charge.captured",
            Some("charge"),
        ) => id(&obj["id"], "ch_"),
        (
            "refund.created" | "refund.updated" | "refund.failed" | "charge.refund.updated",
            Some("refund"),
        ) => id(&obj["charge"], "ch_"),
        _ => None,
    };
    let Some(charge) = charge else { return Ok(()) };
    let mut current = sandbox(
        &[],
        &[
            "get",
            &format!("/v1/charges/{charge}"),
            "--stripe-account",
            account,
            "-e",
            "refunds",
        ],
    )
    .await
    .ok_or_else(unavailable)?;
    if current["object"] != "charge" || current["id"] != charge {
        return Err(unavailable());
    }
    if current["paid"] != true || current["captured"] != true || current["status"] != "succeeded" {
        return Ok(());
    }
    let mut list = current["refunds"].take();
    let Some(intent) = id(&current["payment_intent"], "pi_") else {
        return Ok(());
    };
    let order = match current["metadata"]["oem_order_id"]
        .as_str()
        .and_then(|s| Uuid::parse_str(s).ok())
    {
        Some(o) => o,
        None => match repo::mapped_order(pool, account, intent)
            .await
            .map_err(db)?
        {
            Some(o) => o,
            None => return Ok(()),
        },
    };
    let q = {
        let mut tx = repo::scoped(pool, account).await.map_err(db)?;
        let Some(q) = repo::load(&mut tx, order).await.map_err(db)? else {
            return Ok(());
        };
        q
    };
    if q.session_id.is_none()
        || current["currency"] != "usd"
        || current["amount_captured"] != q.total()
    {
        return Err(unavailable());
    }
    let s = session(&q).await?;
    if s["payment_intent"] != intent || s["payment_status"] != "paid" || s["status"] != "complete" {
        return Err(unavailable());
    }
    let mut refunds = Vec::new();
    let mut cursors = std::collections::HashSet::new();
    loop {
        let page = list["data"].as_array().ok_or_else(unavailable)?;
        for r in page {
            if r["status"] != "succeeded" {
                continue;
            }
            if r["object"] != "refund"
                || r["charge"] != charge
                || r["payment_intent"] != intent
                || r["currency"] != "usd"
            {
                return Err(unavailable());
            }
            refunds.push((
                id(&r["id"], "re_").ok_or_else(unavailable)?.to_owned(),
                cents(&r["amount"])?,
            ));
        }
        if !list["has_more"].as_bool().ok_or_else(unavailable)? {
            break;
        }
        let after = page
            .last()
            .and_then(|r| id(&r["id"], "re_"))
            .ok_or_else(unavailable)?;
        if !cursors.insert(after.to_owned()) {
            return Err(unavailable());
        }
        list = crate::connect::provider::refund_page(account, charge, after)
            .await
            .ok_or_else(unavailable)?;
    }
    Payment {
        account,
        order,
        intent,
        event: key,
    }
    .record(pool, &s, &refunds)
    .await
}

#[cfg(test)]
#[path = "fulfillment_tests.rs"]
mod fulfillment_tests;
