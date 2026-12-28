use super::repository::{self, Offer};
use crate::error::{error, ApiError, ApiResult};
use axum::http::StatusCode;
use serde::{Deserialize, Serialize};
use sqlx::{PgConnection, PgPool};
use uuid::{uuid, Uuid};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Item {
    store: String,
    sku: String,
    quantity: i32,
}

#[derive(Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Review {
    store: String,
    sku: String,
    pub quantity: i32,
    name: String,
    currency: String,
    unit_price_minor: i32,
    subtotal: i32,
    discount: i32,
    shipping: i32,
    tax: i32,
    total: i32,
}

impl Review {
    pub(crate) fn matches_offer(
        &self,
        sku: &str,
        name: &str,
        price: i32,
        quantity: i32,
        charges: [i32; 3],
    ) -> bool {
        self.sku == sku
            && self.name == name
            && self.currency == "USD"
            && self.quantity == quantity
            && self.unit_price_minor == price
            && charges == [self.discount, self.shipping, self.tax]
            && totals(price, quantity, self.discount, self.shipping, self.tax)
                == Some((self.subtotal, self.total))
    }
}

#[derive(Serialize)]
pub struct Draft {
    order_id: Uuid,
    status: &'static str,
    total: i32,
}

pub fn invalid() -> ApiError {
    error(
        StatusCode::BAD_REQUEST,
        "INVALID_INPUT",
        "Check the cart details.",
    )
}
fn missing() -> ApiError {
    error(
        StatusCode::NOT_FOUND,
        "PRODUCT_UNAVAILABLE",
        "Product unavailable.",
    )
}
fn db(_: sqlx::Error) -> ApiError {
    error(
        StatusCode::INTERNAL_SERVER_ERROR,
        "DB_ERROR",
        "Cart unavailable.",
    )
}
fn conflict(code: &'static str) -> ApiError {
    error(
        StatusCode::CONFLICT,
        code,
        "Review the cart before continuing.",
    )
}

fn resolve(store: &str, sku: &str, quantity: i32) -> ApiResult<Uuid> {
    if quantity < 1
        || [store, sku]
            .iter()
            .any(|v| !(1..=64).contains(&v.chars().count()) || v.contains('\0'))
    {
        return Err(invalid());
    }
    match store {
        "cedar" => Ok(uuid!("10000000-0000-4000-8000-000000000001")),
        "birch" => Ok(uuid!("10000000-0000-4000-8000-000000000002")),
        _ => Err(missing()),
    }
}

// The same amount limits and discount policy apply to the cart and checkout.
pub(crate) fn totals(
    price: i32,
    quantity: i32,
    discount: i32,
    shipping: i32,
    tax: i32,
) -> Option<(i32, i32)> {
    let subtotal = price.checked_mul(quantity)?;
    let net = subtotal.checked_sub(discount)?;
    let total = net.checked_add(shipping)?.checked_add(tax)?;
    (price > 0
        && quantity > 0
        && discount >= 0
        && net > 0
        && shipping >= 0
        && tax >= 0
        && (50..=99_999_999).contains(&total))
    .then_some((subtotal, total))
}

async fn calculate(
    conn: &mut PgConnection,
    business: Uuid,
    item: Item,
) -> ApiResult<(Offer, Review)> {
    let offer = repository::offer(conn, business, &item.sku)
        .await
        .map_err(db)?
        .ok_or_else(missing)?;
    if i64::from(item.quantity) > offer.available {
        return Err(conflict("INSUFFICIENT_STOCK"));
    }
    let (subtotal, total) = totals(
        offer.unit_price_minor,
        item.quantity,
        offer.discount,
        offer.shipping,
        offer.tax,
    )
    .ok_or_else(|| conflict("INVALID_OFFER"))?;
    let review = Review {
        store: item.store,
        sku: item.sku,
        quantity: item.quantity,
        name: offer.name.clone(),
        currency: "USD".into(),
        unit_price_minor: offer.unit_price_minor,
        subtotal,
        discount: offer.discount,
        shipping: offer.shipping,
        tax: offer.tax,
        total,
    };
    Ok((offer, review))
}

pub async fn review(pool: &PgPool, item: Item) -> ApiResult<Review> {
    let business = resolve(&item.store, &item.sku, item.quantity)?;
    let mut conn = pool.begin().await.map_err(db)?;
    Ok(calculate(&mut conn, business, item).await?.1)
}

pub async fn confirm(pool: &PgPool, request: Uuid, key: Uuid, input: Review) -> ApiResult<Draft> {
    let business = resolve(&input.store, &input.sku, input.quantity)?;
    let mut tx = crate::telemetry::begin(pool).await.map_err(db)?;
    let (order_id, total) = if let Some((id, original)) = repository::prior(&mut tx, business, key)
        .await
        .map_err(db)?
    {
        if original.0 != input {
            return Err(conflict("IDEMPOTENCY_CONFLICT"));
        }
        (id, original.total)
    } else {
        let item = Item {
            store: input.store.clone(),
            sku: input.sku.clone(),
            quantity: input.quantity,
        };
        let (offer, current) = calculate(&mut tx, business, item).await?;
        if current != input {
            tracing::warn!(request_id=%request,"cart review mismatch");
            return Err(conflict("PRICE_CHANGED"));
        }
        let id = repository::save(&mut tx, business, key, request, &offer, &current)
            .await
            .map_err(db)?;
        (id, current.total)
    };
    tx.commit().await.map_err(db)?;
    Ok(Draft {
        order_id,
        status: "draft",
        total,
    })
}

#[cfg(test)]
mod tests {
    use super::totals;
    #[test]
    fn discount_and_amount_boundaries() {
        assert_eq!(totals(100, 3, 250, 0, 0), Some((300, 50)));
        assert_eq!(totals(100, 3, 251, 0, 0), None);
        assert_eq!(totals(100, 3, 300, 500, 0), None);
        assert_eq!(totals(100, 3, 301, 500, 0), None);
        assert_eq!(totals(100, 3, -1, 0, 0), None);
        assert_eq!(totals(i32::MAX, 2, 0, 0, 0), None);
        assert_eq!(totals(99_999_999, 1, 0, 0, 1), None);
    }
}
