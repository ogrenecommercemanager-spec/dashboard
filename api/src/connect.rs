pub(crate) mod provider;
mod repository;
use crate::{
    error::{error, ApiError, ApiResult, RequestId},
    state::AppState,
    tenancy::Context,
};
use axum::{
    body::Bytes,
    extract::State,
    http::{header, HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    Extension, Json,
};
use serde_json::{json, Value};
use std::time::{SystemTime, UNIX_EPOCH};
use uuid::Uuid;

use hmac::{Hmac, Mac};
use sha2::Sha256;

pub(crate) fn verified(raw: &[u8], header: &str, secret: &[u8], now: u64) -> Option<Value> {
    let fields = || header.split(',').filter_map(|s| s.trim().split_once('='));
    let mut times = fields().filter(|(k, _)| *k == "t");
    let timestamp = times.next()?.1;
    if secret.is_empty() || times.next().is_some() || now.abs_diff(timestamp.parse().ok()?) > 300 {
        return None;
    }
    let mut mac = Hmac::<Sha256>::new_from_slice(secret).ok()?;
    mac.update(timestamp.as_bytes());
    mac.update(b".");
    mac.update(raw);
    if !fields().any(|(k, v)| {
        if k != "v1" || v.len() != 64 || !v.bytes().all(|b| b.is_ascii_hexdigit()) {
            return false;
        }
        let mut signature = [0; 32];
        for (i, byte) in signature.iter_mut().enumerate() {
            let Ok(n) = u8::from_str_radix(&v[i * 2..i * 2 + 2], 16) else {
                return false;
            };
            *byte = n;
        }
        mac.clone().verify_slice(&signature).is_ok()
    }) {
        return None;
    }
    serde_json::from_slice(raw).ok()
}
fn payout_warning(a: &Value) -> Option<String> {
    let req = &a["requirements"];
    let entries = req["entries"].as_array()?;
    // The summary is account-wide. Never attribute another task's deadline to the bank.
    if let [entry] = entries.as_slice() {
        if entry["description"]
            == "identity.business_details.documents.bank_account_ownership_verification"
            && entry["impact"]["restricts_payouts"]["deadline"]["status"] == "currently_due"
            && req["summary"]["minimum_deadline"]["status"] == "currently_due"
        {
            return req["summary"]["minimum_deadline"]["time"]
                .as_str()
                .map(str::to_owned);
        }
    }
    None
}

fn state(id: &str, a: &Value) -> Option<&'static str> {
    if a["livemode"] != false || a["object"] != "v2.core.account" || a["id"] != id {
        return None;
    }
    if a["closed"] == true {
        return Some("restricted");
    }
    if a["closed"] != false {
        return None;
    }
    let caps = &a["configuration"]["merchant"]["capabilities"];
    match (
        caps["card_payments"]["status"].as_str()?,
        caps["stripe_balance"]["payouts"]["status"].as_str()?,
    ) {
        ("active", "active") => Some("ready"),
        ("restricted" | "unsupported", _) | (_, "restricted" | "unsupported") => Some("restricted"),
        _ => Some("pending"),
    }
}
fn unavailable() -> ApiError {
    error(
        StatusCode::SERVICE_UNAVAILABLE,
        "UNAVAILABLE",
        "Could not verify Stripe sandbox status.",
    )
}
fn db(_: sqlx::Error) -> ApiError {
    unavailable()
}
fn denied() -> ApiError {
    error(StatusCode::FORBIDDEN, "FORBIDDEN", "Owner access required.")
}
fn response(value: Value) -> Response {
    ([(header::CACHE_CONTROL, "no-store")], Json(value)).into_response()
}

pub async fn status(State(s): State<AppState>, c: Context) -> ApiResult<Response> {
    let mut tx = repository::owner(&s.pool, &c)
        .await
        .map_err(db)?
        .ok_or_else(denied)?;
    let mut status = repository::status(&mut tx, c.business)
        .await
        .map_err(db)?
        .unwrap_or_else(|| "disconnected".into());
    // Expired positive evidence must be revalidated before returning true.
    // Only a signed event can produce the first ready state.
    if status == "expired" {
        let id = repository::mapping(&mut tx, c.business)
            .await
            .map_err(db)?
            .ok_or_else(unavailable)?;
        if !repository::lock_account(&mut tx, &id).await.map_err(db)? {
            return Err(unavailable());
        }
        if repository::status(&mut tx, c.business)
            .await
            .map_err(db)?
            .as_deref()
            == Some("expired")
        {
            let (next, warning) = provider::current(&id).await.unwrap_or(("unknown", None));
            status = next.to_owned();
            repository::update(
                &mut tx,
                &id,
                None,
                c.request_id,
                &status,
                warning.as_deref(),
            )
            .await
            .map_err(db)?;
        } else {
            status = repository::status(&mut tx, c.business)
                .await
                .map_err(db)?
                .ok_or_else(unavailable)?;
        }
    }
    let mut body = json!({"status":status,"payment_ready":status=="ready"});
    if status == "ready" {
        if let Some(deadline) = repository::warning(&mut tx, c.business).await.map_err(db)? {
            body["payout_warning_at"] = json!(deadline);
        }
    }
    tx.commit().await.map_err(db)?;
    Ok(response(body))
}

async fn account(s: &AppState, c: &Context) -> ApiResult<String> {
    let mut tx = repository::owner(&s.pool, c)
        .await
        .map_err(db)?
        .ok_or_else(denied)?;
    let mapped = repository::mapping(&mut tx, c.business).await.map_err(db)?;
    tx.commit().await.map_err(db)?;
    if let Some(id) = mapped {
        return Ok(id);
    }
    let id = provider::create(c.business).await.ok_or_else(unavailable)?;
    let mut tx = repository::owner(&s.pool, c)
        .await
        .map_err(db)?
        .ok_or_else(denied)?;
    repository::bind(&mut tx, c, &id).await.map_err(db)?;
    if repository::mapping(&mut tx, c.business)
        .await
        .map_err(db)?
        .as_ref()
        != Some(&id)
    {
        return Err(unavailable());
    }
    tx.commit().await.map_err(db)?;
    Ok(id)
}
pub async fn link(State(s): State<AppState>, c: Context) -> ApiResult<Response> {
    let id = account(&s, &c).await?;
    let url = provider::link(&id).await.ok_or_else(unavailable)?;
    let mut tx = repository::owner(&s.pool, &c)
        .await
        .map_err(db)?
        .ok_or_else(denied)?;
    if repository::mapping(&mut tx, c.business)
        .await
        .map_err(db)?
        .as_ref()
        != Some(&id)
    {
        return Err(denied());
    }
    tx.commit().await.map_err(db)?;
    Ok(response(json!({"url":url})))
}

fn invalid() -> ApiError {
    error(
        StatusCode::UNAUTHORIZED,
        "UNAUTHORIZED",
        "Invalid webhook signature or sandbox event.",
    )
}
fn event_scope(event: &Value) -> ApiResult<Option<(&str, &str)>> {
    if event["livemode"] != false || event["object"] != "v2.core.event" {
        return Err(invalid());
    }
    let kind = event["type"].as_str().ok_or_else(invalid)?;
    let reference = &event["related_object"];
    let legacy_update = kind == "v1.account.updated" && reference["type"] == "account";
    let core_update = (kind.starts_with("v2.core.account.")
        || kind.starts_with("v2.core.account["))
        && reference["type"] == "v2.core.account";
    if !legacy_update && !core_update {
        return Ok(None);
    }
    let id = reference["id"].as_str().ok_or_else(invalid)?;
    // Connected-account thin events carry the originating account as context.
    if legacy_update && event["context"].as_str() != Some(id) {
        return Err(invalid());
    }
    let key = event["id"].as_str().ok_or_else(invalid)?;
    if !id.starts_with("acct_") || !key.starts_with("evt_") {
        return Err(invalid());
    }
    Ok(Some((id, key)))
}
async fn reconcile(s: &AppState, id: &str, key: &str, request: Uuid) -> ApiResult<&'static str> {
    let mut tx = s.pool.begin().await.map_err(db)?;
    if !repository::lock_account(&mut tx, id).await.map_err(db)? {
        return Ok("unmapped");
    }
    if repository::seen(&mut tx, key).await.map_err(db)? {
        return Ok("duplicate");
    }
    // Serialize retrieval per account. A late notification cannot overwrite a newer snapshot.
    let snapshot = provider::current(id).await;
    let current = snapshot.as_ref().map(|s| s.0);
    repository::update(
        &mut tx,
        id,
        current.map(|_| key),
        request,
        current.unwrap_or("unknown"),
        snapshot.as_ref().and_then(|s| s.1.as_deref()),
    )
    .await
    .map_err(db)?;
    tx.commit().await.map_err(db)?;
    current.ok_or_else(unavailable)
}
pub async fn webhook(
    State(s): State<AppState>,
    Extension(RequestId(request)): Extension<RequestId>,
    headers: HeaderMap,
    raw: Bytes,
) -> ApiResult<Response> {
    let mut signatures = headers.get_all("stripe-signature").iter();
    let sig = signatures
        .next()
        .and_then(|v| v.to_str().ok())
        .filter(|_| signatures.next().is_none())
        .ok_or_else(invalid)?;
    let secret = std::env::var("OEM_STRIPE_WEBHOOK_SECRET").map_err(|_| unavailable())?;
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| unavailable())?
        .as_secs();
    let event = verified(&raw, sig, secret.as_bytes(), now).ok_or_else(invalid)?;
    let result = match event_scope(&event)? {
        None => "ignored",
        Some((id, key)) => reconcile(&s, id, key, request).await?,
    };
    tracing::info!(%request,result,"sandbox account event");
    Ok(response(json!({"received":true})))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn signed_bytes_only() {
        let body = br#"{"livemode":false}"#;
        let mut mac = Hmac::<Sha256>::new_from_slice(b"example").unwrap();
        mac.update(b"1000.");
        mac.update(body);
        let sig = format!("t=1000,v1=bad,v1={:x}", mac.finalize().into_bytes());
        assert!(verified(body, &sig, b"example", 1000).is_some());
        for t in [699, 1301] {
            assert!(verified(body, &sig, b"example", t).is_none());
        }
        assert!(verified(body, &sig, b"wrong", 1000).is_none());
        assert!(verified(body, &format!("{sig},t=1000"), b"example", 1000).is_none());
        assert!(verified(br#"{"livemode":true}"#, &sig, b"example", 1000).is_none());
    }
    #[test]
    fn connected_account_thin_update_requires_matching_context() {
        let mut e = json!({"object":"v2.core.event","id":"evt_test_a","type":"v1.account.updated",
            "livemode":false,"related_object":{"type":"account","id":"acct_a"}});
        assert!(event_scope(&e).is_err());
        e["context"] = json!("acct_b");
        assert!(event_scope(&e).is_err());
        e["context"] = json!("acct_a");
        assert_eq!(
            event_scope(&e).unwrap_or_default(),
            Some(("acct_a", "evt_test_a"))
        );
        e["type"] = json!("v1.account.external_account.updated");
        assert!(matches!(event_scope(&e), Ok(None)));
        e["type"] = json!("v1.account.updated");
        e["object"] = json!("event");
        assert!(event_scope(&e).is_err());
    }

    #[test]
    fn only_verified_sandbox_account_state() {
        let mut event = json!({"object":"v2.core.event","id":"evt_a","type":"v2.core.account[configuration.merchant].capability_status_updated","livemode":false,"related_object":{"type":"v2.core.account","id":"acct_a"}});
        assert_eq!(
            event_scope(&event).ok().flatten(),
            Some(("acct_a", "evt_a"))
        );
        event["livemode"] = json!(true);
        assert!(event_scope(&event).is_err());
        let mut a = json!({"object":"v2.core.account","closed":false,"livemode":false,"id":"acct_a","configuration":{"merchant":{"capabilities":{"card_payments":{"status":"active"},"stripe_balance":{"payouts":{"status":"active"}}}}}});
        assert_eq!(state("acct_a", &a), Some("ready"));
        assert_eq!(state("acct_b", &a), None);
        for status in ["pending", "restricted", "unknown"] {
            a["configuration"]["merchant"]["capabilities"]["stripe_balance"]["payouts"]["status"] =
                json!(status);
            assert_ne!(state("acct_a", &a), Some("ready"));
        }
        a["closed"] = json!(true);
        assert_eq!(state("acct_a", &a), Some("restricted"));
    }
}
