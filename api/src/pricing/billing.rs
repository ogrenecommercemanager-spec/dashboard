// Local Checkout setup only. Never trust a redirect, caller-provided ID or payment status.
use super::repository as repo;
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
        "Could not verify billing setup.",
    )
}
fn db(_: sqlx::Error) -> ApiError {
    unavailable()
}
fn result(state: &str, url: &str) -> Value {
    json!({"state":state,"url":url})
}
fn link(s: &Value) -> ApiResult<Value> {
    let url = s["url"]
        .as_str()
        .filter(|u| u.starts_with("https://checkout.stripe.com/"))
        .ok_or_else(unavailable)?;
    Ok(result("open", url))
}
fn verified_method(s: &Value, customer: &str) -> ApiResult<String> {
    let intent = &s["setup_intent"];
    let method = &intent["payment_method"];
    if intent["object"] != "setup_intent"
        || intent["livemode"] != false
        || intent["status"] != "succeeded"
        || intent["customer"] != customer
        || method["object"] != "payment_method"
        || method["livemode"] != false
        || method["customer"] != customer
        || method["type"] != "card"
    {
        return Err(unavailable());
    }
    method["id"]
        .as_str()
        .filter(|id| id.starts_with("pm_"))
        .map(str::to_owned)
        .ok_or_else(unavailable)
}
fn matches_business(s: &Value, customer: &str, business: &str) -> bool {
    s["object"] == "checkout.session"
        && s["mode"] == "setup"
        && s["customer"] == customer
        && s["client_reference_id"] == business
}
pub(super) async fn run(pool: &PgPool, c: Context, start: bool) -> ApiResult<Value> {
    let mut tx = repo::begin(pool, &c).await.map_err(db)?;
    if !matches!(repo::access(&mut tx,&c).await.map_err(db)?,Some((side,_)) if side=="owner") {
        return Err(error(StatusCode::FORBIDDEN, "FORBIDDEN", "Owner required."));
    }
    let terms = repo::state(&mut tx, c.business).await.map_err(db)?;
    if repo::exempt(&mut tx, c.business).await.map_err(db)?
        || !matches!(terms.active.as_str(), "monthly" | "hybrid" | "info")
    {
        return Ok(result("not_required", ""));
    }
    let prior = repo::setup(&mut tx, c.business).await.map_err(db)?;
    if prior.as_ref().is_some_and(|p| p.saved) {
        return Ok(result("saved", ""));
    }
    if !start {
        return Ok(result(
            if prior.is_some() {
                "pending"
            } else {
                "required"
            },
            "",
        ));
    }
    let business = c.business.to_string();
    let (customer, key) = if let Some(p) = prior {
        let s = sandbox(
            &[],
            &[
                "get",
                &format!("/v1/checkout/sessions/{}", p.session_id),
                "-e",
                "setup_intent.payment_method",
            ],
        )
        .await
        .ok_or_else(unavailable)?;
        if s["id"] != p.session_id || !matches_business(&s, &p.customer_id, &business) {
            return Err(unavailable());
        }
        match s["status"].as_str() {
            Some("open") => return link(&s),
            Some("complete") => {
                let method = verified_method(&s, &p.customer_id)?;
                repo::confirm(&mut tx, &c, &method).await.map_err(db)?;
                tx.commit().await.map_err(db)?;
                return Ok(result("saved", ""));
            }
            Some("expired") => (p.customer_id, format!("renew-{}", p.session_id)),
            _ => return Err(unavailable()),
        }
    } else {
        let v = sandbox(
            &[],
            &[
                "post",
                "/v1/customers",
                "-d",
                &format!("metadata[business_id]={business}"),
                "-i",
                &format!("oem-customer-{business}"),
            ],
        )
        .await
        .ok_or_else(unavailable)?;
        if v["object"] != "customer" || v["metadata"]["business_id"] != business {
            return Err(unavailable());
        }
        let id = v["id"]
            .as_str()
            .filter(|x| x.starts_with("cus_"))
            .ok_or_else(unavailable)?;
        (id.to_owned(), format!("oem-setup-{business}"))
    };
    let origin = std::env::var("OEM_DASHBOARD_ORIGIN").map_err(|_| unavailable())?;
    origin
        .strip_prefix("http://127.0.0.1:")
        .and_then(|p| p.parse::<u16>().ok())
        .ok_or_else(unavailable)?;
    let s = sandbox(
        &[],
        &[
            "post",
            "/v1/checkout/sessions",
            "-i",
            &key,
            "-d",
            "mode=setup",
            "-d",
            "allowed_payment_method_types[]=card",
            "-d",
            &format!("customer={customer}"),
            "-d",
            &format!("client_reference_id={business}"),
            "-d",
            &format!("success_url={origin}/?billing=return"),
            "-d",
            &format!("cancel_url={origin}/?billing=cancel"),
        ],
    )
    .await
    .ok_or_else(unavailable)?;
    if !matches_business(&s, &customer, &business) || s["status"] != "open" {
        return Err(unavailable());
    }
    let response = link(&s)?;
    let id = s["id"].as_str().ok_or_else(unavailable)?;
    repo::session(&mut tx, &c, &customer, id)
        .await
        .map_err(db)?;
    tx.commit().await.map_err(db)?;
    Ok(response)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn setup_requires_same_test_customer_and_completed_card() {
        let session = json!({"object":"checkout.session","mode":"setup","customer":"cus_A","client_reference_id":"tenantA",
 "setup_intent":{"object":"setup_intent","customer":"cus_A","livemode":false,"status":"succeeded",
 "payment_method":{"object":"payment_method","type":"card","livemode":false,"customer":"cus_A","id":"pm_fixture"}}});
        assert!(matches_business(&session, "cus_A", "tenantA"));
        assert!(!matches_business(&session, "cus_A", "tenantB"));
        assert!(!matches_business(&session, "cus_B", "tenantA"));
        assert_eq!(
            verified_method(&session, "cus_A").ok().as_deref(),
            Some("pm_fixture")
        );
        for (path, value) in [
            ("/setup_intent/customer", json!("cus_B")),
            ("/setup_intent/status", json!("requires_action")),
            ("/setup_intent/livemode", json!(true)),
            ("/setup_intent/payment_method/livemode", json!(true)),
            ("/setup_intent/payment_method/customer", json!("cus_B")),
            (
                "/setup_intent/payment_method/type",
                json!("us_bank_account"),
            ),
            ("/setup_intent/payment_method", json!("pm_unexpanded")),
        ] {
            let mut invalid = session.clone();
            *invalid.pointer_mut(path).unwrap() = value;
            assert!(verified_method(&invalid, "cus_A").is_err(), "{path}");
        }
        assert!(link(&json!({"url":"https://checkout.stripe.com.example.invalid/"})).is_err());
    }
}
