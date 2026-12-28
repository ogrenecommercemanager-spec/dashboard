//! Local-only transport. The CLI owns the sandbox credential. Never log its output.
use serde_json::{json, Value};
use std::{env, time::Duration};
use tokio::{process::Command, time::timeout};
use uuid::Uuid;

async fn call(args: &[&str]) -> Option<Value> {
    sandbox(&["v2", "core"], args).await
}
pub(crate) async fn sandbox(prefix: &[&str], args: &[&str]) -> Option<Value> {
    let value = invoke(prefix, args).await?;
    (value["livemode"] == false).then_some(value)
}

// Stripe list envelopes lack livemode. Only use after validating the parent
// sandbox charge. The caller verifies every refund against that charge.
pub(crate) async fn refund_page(account: &str, charge: &str, after: &str) -> Option<Value> {
    let value = invoke(
        &[],
        &[
            "get",
            "/v1/refunds",
            "--stripe-account",
            account,
            "-d",
            &format!("charge={charge}"),
            "-d",
            &format!("starting_after={after}"),
            "-d",
            "limit=100",
        ],
    )
    .await?;
    (value["object"] == "list" && value["livemode"] != true).then_some(value)
}

pub(crate) async fn invoke(prefix: &[&str], args: &[&str]) -> Option<Value> {
    let bin = env::var("OEM_STRIPE_CLI").ok()?;
    let config = env::var("OEM_STRIPE_SANDBOX_CONFIG").ok()?;
    let mut command = Command::new(bin);
    command
        .env_remove("OEM_STRIPE_WEBHOOK_SECRET")
        .env_remove("OEM_CHECKOUT_WEBHOOK_SECRET")
        .env_remove("OEM_BILLING_WEBHOOK_SECRET")
        .env_remove("DATABASE_URL")
        .env_remove("STRIPE_API_KEY")
        .env_remove("STRIPE_PROJECT_NAME")
        .args(["--config", &config])
        .args(prefix)
        .args(args)
        .kill_on_drop(true);
    let output = timeout(Duration::from_secs(10), command.output())
        .await
        .ok()?
        .ok()?;
    if !output.status.success() {
        return None;
    }
    serde_json::from_slice(&output.stdout).ok()
}

pub async fn create(business: Uuid) -> Option<String> {
    let key = format!("oem-sandbox-{business}");
    let value = call(&[
        "accounts",
        "create",
        "--identity.country",
        "US",
        "--dashboard",
        "full",
        "--defaults.responsibilities.fees-collector",
        "stripe",
        "--defaults.responsibilities.losses-collector",
        "stripe",
        "--configuration.merchant.capabilities.card-payments.requested=true",
        "-i",
        &key,
    ])
    .await?;
    if value["object"] != "v2.core.account" {
        return None;
    }
    Some(value["id"].as_str()?.to_owned())
}
pub async fn link(id: &str) -> Option<String> {
    let origin = env::var("OEM_DASHBOARD_ORIGIN").ok()?;
    origin
        .strip_prefix("http://127.0.0.1:")?
        .parse::<u16>()
        .ok()?;
    let data = json!({"account":id,"use_case":{"type":"account_onboarding","account_onboarding":{
 "refresh_url":format!("{origin}/?stripe=retry"),"return_url":format!("{origin}/?stripe=return")}}});
    let value = call(&["account_links", "create", "-d", &data.to_string()]).await?;
    if value["object"] != "v2.core.account_link" || value["account"] != id {
        return None;
    }
    let url = value["url"].as_str()?;
    url.starts_with("https://connect.stripe.com/")
        .then(|| url.to_owned())
}
pub async fn current(id: &str) -> Option<(&'static str, Option<String>)> {
    let value = call(&[
        "accounts",
        "retrieve",
        id,
        "--include",
        "configuration.merchant",
        "--include",
        "requirements",
    ])
    .await?;
    Some((super::state(id, &value)?, super::payout_warning(&value)))
}
