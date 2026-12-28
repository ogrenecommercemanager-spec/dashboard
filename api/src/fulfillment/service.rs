use super::repository::{self, Source};
use crate::{
    error::{error, ApiError, ApiResult},
    tenancy::{self, Context},
};
use axum::http::StatusCode;
use uuid::Uuid;

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Change {
    pub status: String,
    pub tracking: String,
    pub quantity: i32,
}

#[derive(serde::Serialize)]
pub struct Fulfillment {
    order_id: Uuid,
    product: String,
    status: String,
    tracking: String,
    quantity: i32,
}

pub fn invalid() -> ApiError {
    error(
        StatusCode::BAD_REQUEST,
        "INVALID_INPUT",
        "Check order, quantity and tracking.",
    )
}
fn conflict() -> ApiError {
    error(
        StatusCode::CONFLICT,
        "FULFILLMENT_CONFLICT",
        "Refresh the order and verify payment, quantity and status.",
    )
}
fn db(_: sqlx::Error) -> ApiError {
    error(
        StatusCode::INTERNAL_SERVER_ERROR,
        "DB_ERROR",
        "Fulfillment unavailable.",
    )
}

fn status(row: &Source) -> &str {
    if row.shipped == Some(true) {
        return row.status.as_deref().unwrap_or("shipped");
    }
    if row.cancelled || row.remaining == 0 || (row.captured && row.balance <= 0) {
        return "cancelled";
    }
    if !row.captured
        || row.balance <= 0
        || row.refund_pending
        || row.disputed
        || row.shipped.is_none()
    {
        return "blocked";
    }
    row.status.as_deref().unwrap_or("pending")
}

fn valid(change: &Change) -> bool {
    change.quantity > 0
        && match change.status.as_str() {
            "shipped" => {
                (1..=100).contains(&change.tracking.len())
                    && change.tracking.as_bytes()[0].is_ascii_alphanumeric()
                    && change
                        .tracking
                        .bytes()
                        .all(|c| c.is_ascii_alphanumeric() || b" ._-".contains(&c))
            }
            "ready_for_pickup" | "picked_up" => change.tracking.is_empty(),
            _ => false,
        }
}

pub async fn run(
    pool: &sqlx::PgPool,
    c: Context,
    order: Uuid,
    input: Option<Change>,
) -> ApiResult<Fulfillment> {
    let mut tx = crate::telemetry::begin(pool).await.map_err(db)?;
    tenancy::set_context(&mut tx, &c.subject, c.business)
        .await
        .map_err(db)?;
    if !tenancy::allowed(&mut tx, &c.subject, c.business, "orders.fulfill")
        .await
        .map_err(db)?
    {
        return Err(error(
            StatusCode::FORBIDDEN,
            "FORBIDDEN",
            "Fulfillment access required.",
        ));
    }
    if input.is_some() {
        crate::checkout::lock_payment(&mut tx, order)
            .await
            .map_err(db)?;
    }
    let row = repository::load(&mut tx, c.business, order)
        .await
        .map_err(db)?
        .ok_or_else(|| error(StatusCode::NOT_FOUND, "NOT_FOUND", "Order not found."))?;
    let current = status(&row).to_owned();
    let mut result = Fulfillment {
        order_id: order,
        product: row.product,
        status: current,
        tracking: row.tracking.unwrap_or_default(),
        quantity: if row.shipped == Some(true) {
            row.quantity.unwrap_or(row.remaining)
        } else {
            row.remaining
        },
    };
    if let Some(mut change) = input {
        change.tracking = change.tracking.trim().to_owned();
        if !valid(&change) {
            return Err(invalid());
        }
        if change.quantity != result.quantity {
            return Err(conflict());
        }
        if result.status == change.status && result.tracking == change.tracking {
            return Ok(result);
        }
        match (result.status.as_str(), change.status.as_str()) {
            ("pending", "shipped" | "ready_for_pickup") | ("ready_for_pickup", "picked_up") => {}
            _ => return Err(conflict()),
        }
        repository::append(&mut tx, c.business, order, c.request_id, &change)
            .await
            .map_err(db)?;
        if change.status != "ready_for_pickup"
            && !repository::handoff(&mut tx, c.business, order)
                .await
                .map_err(db)?
        {
            return Err(conflict());
        }
        result.status = change.status;
        result.tracking = change.tracking;
    }
    tx.commit().await.map_err(db)?;
    Ok(result)
}
