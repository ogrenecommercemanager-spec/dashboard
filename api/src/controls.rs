// Operator-managed file outside the web root. A configured but unreadable or
// malformed file freezes initiation. Reads and event ingestion remain available.
use crate::error::{error, ApiResult};
use axum::http::StatusCode;

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Pauses {
    checkout: bool,
    enrollment: bool,
    refunds: bool,
    transfers: bool,
}

pub(crate) enum Action {
    Checkout,
    Enrollment,
    Refund,
    Transfer,
}
pub(crate) async fn allow(action: Action) -> ApiResult<()> {
    let Some(path) = std::env::var_os("OEM_PAUSE_FILE") else {
        return Ok(());
    };
    let paused = || {
        error(
            StatusCode::SERVICE_UNAVAILABLE,
            "UNAVAILABLE",
            "OEM has temporarily paused this action.",
        )
    };
    let bytes = tokio::fs::read(path).await.map_err(|_| paused())?;
    let flags: Pauses = serde_json::from_slice(&bytes).map_err(|_| paused())?;
    if match action {
        Action::Checkout => flags.checkout,
        Action::Enrollment => flags.enrollment,
        Action::Refund => flags.refunds,
        Action::Transfer => flags.transfers,
    } {
        return Err(paused());
    }
    Ok(())
}
