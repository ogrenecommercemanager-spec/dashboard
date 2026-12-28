use super::{repository, Adapter, Job, Outcome, PgPool, Uuid};
use crate::{
    error::{error, ApiResult},
    state::AppState,
    tenancy::{self, Context},
};
use axum::{
    extract::{rejection::JsonRejection, State},
    http::StatusCode,
    Json,
};
use std::process::Stdio;
use tokio::{io::AsyncWriteExt, process::Command};

#[derive(serde::Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Preferences {
    pub device: Uuid,
    pub orders: bool,
    pub fulfillment: bool,
    pub management: bool,
}

pub(crate) async fn save(
    State(s): State<AppState>,
    c: Context,
    body: Result<Json<Preferences>, JsonRejection>,
) -> ApiResult<Json<Preferences>> {
    let Json(input) = body.map_err(|_| {
        error(
            StatusCode::BAD_REQUEST,
            "INVALID_INPUT",
            "Check device and alert settings.",
        )
    })?;
    configure(&s.pool, c, &input).await?;
    Ok(Json(input))
}
pub(super) async fn configure(pool: &PgPool, c: Context, p: &Preferences) -> ApiResult<()> {
    let db = |_| {
        error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "DB_ERROR",
            "Preferences unavailable.",
        )
    };
    let mut tx = crate::telemetry::begin(pool).await.map_err(db)?;
    tenancy::set_context(&mut tx, &c.subject, c.business)
        .await
        .map_err(db)?;
    if !tenancy::allowed(&mut tx, &c.subject, c.business, "orders.fulfill")
        .await
        .map_err(db)?
        || (p.management
            && !tenancy::allowed(&mut tx, &c.subject, c.business, "inventory.adjust")
                .await
                .map_err(db)?)
        || !repository::preferences(&mut tx, c.business, p)
            .await
            .map_err(db)?
    {
        return Err(error(
            StatusCode::FORBIDDEN,
            "FORBIDDEN",
            "Check pairing and business access.",
        ));
    }
    tx.commit().await.map_err(db)
}

pub(super) struct Simulator<'a>(pub &'a PgPool);
fn payload(kind: &str) -> String {
    let body = match kind {
        "paid" => "A new order needs attention.",
        "overdue" => "An order awaits fulfillment.",
        "low_stock" => "Review your inventory.",
        _ => "An order has been updated.",
    };
    serde_json::json!({"aps":{"alert":{"title":"OEM","body":body},"sound":"default"}}).to_string()
}
impl Adapter for Simulator<'_> {
    fn channel(&self) -> &str {
        "ios"
    }
    fn honors_key(&self, _: &str) -> bool {
        false
    }
    async fn send(&self, j: &Job) -> Outcome {
        let (device, kind) = match repository::target(self.0, j).await {
            Ok(Some(t)) => t,
            Ok(None) => return Outcome::Suppressed,
            Err(_) => return Outcome::Transient,
        };
        let Ok(mut child) = Command::new("/usr/bin/xcrun")
            .args([
                "simctl",
                "push",
                &device.to_string(),
                "local.oem.catalog",
                "-",
            ])
            .kill_on_drop(true)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
        else {
            return Outcome::Transient;
        };
        let Some(mut input) = child.stdin.take() else {
            return Outcome::Transient;
        };
        if input.write_all(payload(&kind).as_bytes()).await.is_err() {
            return Outcome::Unknown;
        }
        drop(input);
        match child.wait().await {
            Ok(status) if status.success() => Outcome::Accepted,
            _ => Outcome::Unknown,
        }
    }
}

#[test]
fn private_payload() {
    for kind in [
        "paid",
        "overdue",
        "low_stock",
        "refunded",
        "canceled",
        "ready_for_pickup",
        "shipped",
        "picked_up",
    ] {
        let data: serde_json::Value = serde_json::from_str(&payload(kind)).unwrap();
        assert_eq!(data.as_object().unwrap().len(), 1);
        assert_eq!(data["aps"]["alert"]["title"], "OEM");
        assert!(payload(kind).len() < 160);
    }
}
