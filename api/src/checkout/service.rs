use super::repository as repo;
use crate::{
    connect::provider::sandbox,
    error::{error, ApiError, ApiResult},
    tenancy::Context,
};
use axum::http::StatusCode;
use serde_json::{json, Value};
use sqlx::PgPool;
use uuid::Uuid;

pub(super) fn unavailable() -> ApiError {
    error(
        StatusCode::SERVICE_UNAVAILABLE,
        "UNAVAILABLE",
        "Checkout unavailable.",
    )
}
pub(super) fn db(_: sqlx::Error) -> ApiError {
    unavailable()
}
fn blocked() -> ApiError {
    error(
        StatusCode::CONFLICT,
        "CONFLICT",
        "Verify publication, stock, current price and payment readiness.",
    )
}
#[derive(sqlx::FromRow)]
pub(super) struct Quote {
    pub order_id: Uuid,
    pub account: String,
    pub merchandise: i32,
    pub discount: i32,
    pub shipping: i32,
    pub tax: i32,
    pub rate: i32,
    pub fee: i32,
    pub session_id: Option<String>,
    pub paid: bool,
    pub refunded: i32,
    pub quantity: i32,
    pub restocked: i32,
    pub shipped: Option<bool>,
    pub credit_until: i64,
    pub released: bool,
    pub fresh: bool,
}
impl Quote {
    pub(super) fn total(&self) -> i32 {
        self.merchandise + self.shipping + self.tax
    }
    pub(super) fn view(&self, url: &str) -> Value {
        json!({"quantity":self.quantity,"restocked":self.restocked,"shipping_known":self.shipped.is_some(),"shipped":self.shipped.unwrap_or(false),"credit_until":self.credit_until.to_string(),"paid":self.paid,"refunded":self.refunded,"url":url,"total":self.total(),"merchandise":self.merchandise,"discount":self.discount,"shipping":self.shipping,"tax":self.tax,"rate":self.rate,"fee":self.fee})
    }
}
fn quote(i: &repo::Item, order_id: Uuid, account: String) -> ApiResult<Quote> {
    let (subtotal, _) = crate::cart::totals(i.price, i.quantity, i.discount, i.shipping, i.tax)
        .ok_or_else(blocked)?;
    // A legacy offer has no variant. A storefront offer requires the entire
    // approved breakdown, even when different components cancel each other out.
    match (&i.review, &i.variant, i.published) {
        (None, None, None) => {}
        (Some(review), Some(sku), Some(true))
            if review.matches_offer(
                sku,
                &i.name,
                i.price,
                i.quantity,
                [i.discount, i.shipping, i.tax],
            ) => {}
        _ => return Err(blocked()),
    }
    let net = i64::from(subtotal - i.discount);
    if i64::from(i.quantity) > i.available || !(0..=10000).contains(&i.rate) {
        return Err(blocked());
    }
    // Round once on the discounted order, half cents up.
    let fee = ((net * i64::from(i.rate) + 5000) / 10000) as i32;
    Ok(Quote {
        order_id,
        account,
        merchandise: net as i32,
        discount: i.discount,
        shipping: i.shipping,
        tax: i.tax,
        rate: i.rate,
        fee,
        session_id: None,
        paid: false,
        refunded: 0,
        quantity: i.quantity,
        restocked: 0,
        shipped: Some(false),
        credit_until: 0,
        released: false,
        fresh: true,
    })
}
pub(super) fn matches(q: &Quote, s: &Value) -> bool {
    s["object"] == "checkout.session"
        && s["livemode"] == false
        && s["mode"] == "payment"
        && s["currency"] == "usd"
        && s["amount_total"] == q.total()
        && s["client_reference_id"] == q.order_id.to_string()
}
pub(super) trait Sessions {
    fn origin(&self) -> Option<String>;
    async fn request(&self, args: &[&str]) -> Option<Value>;
}

pub(super) struct Stripe;
impl Sessions for Stripe {
    fn origin(&self) -> Option<String> {
        std::env::var("OEM_DASHBOARD_ORIGIN").ok()
    }
    async fn request(&self, args: &[&str]) -> Option<Value> {
        sandbox(&[], args).await
    }
}

pub(super) async fn session(q: &Quote) -> ApiResult<Value> {
    if q.session_id.is_none() {
        return Err(unavailable());
    }
    fetch(q, &Stripe).await
}

async fn fetch(q: &Quote, provider: &impl Sessions) -> ApiResult<Value> {
    let mut args = if let Some(id) = &q.session_id {
        vec!["get".to_owned(), format!("/v1/checkout/sessions/{id}")]
    } else {
        let origin = provider.origin().ok_or_else(unavailable)?;
        origin
            .strip_prefix("http://127.0.0.1:")
            .and_then(|p| p.parse::<u16>().ok())
            .ok_or_else(unavailable)?;
        let mut a = vec![
            "post".to_owned(),
            "/v1/checkout/sessions".into(),
            "-i".into(),
            format!("oem-order-{}", q.order_id),
        ];
        let mut data = |v: String| a.extend(["-d".to_owned(), v]);
        data("mode=payment".into());
        data(format!(
            "payment_intent_data[metadata][oem_order_id]={}",
            q.order_id
        ));
        data("allowed_payment_method_types[]=card".into());
        data(format!("client_reference_id={}", q.order_id));
        data(format!("success_url={origin}/?checkout=return"));
        data(format!("cancel_url={origin}/?checkout=cancel"));
        if q.fee > 0 {
            data(format!(
                "payment_intent_data[application_fee_amount]={}",
                q.fee
            ))
        }
        for (n, (label, amount)) in [
            ("Discounted merchandise", q.merchandise),
            ("Shipping", q.shipping),
            ("Test tax", q.tax),
        ]
        .into_iter()
        .filter(|(_, v)| *v > 0)
        .enumerate()
        {
            data(format!("line_items[{n}][quantity]=1"));
            data(format!("line_items[{n}][price_data][currency]=usd"));
            data(format!("line_items[{n}][price_data][unit_amount]={amount}"));
            data(format!(
                "line_items[{n}][price_data][product_data][name]={label}"
            ));
        }
        a
    };
    args.extend(["--stripe-account".into(), q.account.clone()]);
    let s = provider
        .request(&args.iter().map(String::as_str).collect::<Vec<_>>())
        .await
        .ok_or_else(unavailable)?;
    if !matches(q, &s) || q.session_id.as_ref().is_some_and(|id| s["id"] != *id) {
        return Err(unavailable());
    }
    Ok(s)
}

pub(super) async fn start(pool: &PgPool, c: &Context, input: super::Input) -> ApiResult<Value> {
    start_with(pool, c, input, &Stripe).await
}

async fn start_with(
    pool: &PgPool,
    c: &Context,
    input: super::Input,
    provider: &impl Sessions,
) -> ApiResult<Value> {
    let id = input.order_id;
    let mut tx = repo::owner(pool, c)
        .await
        .map_err(db)?
        .ok_or_else(|| error(StatusCode::FORBIDDEN, "FORBIDDEN", "Owner required."))?;
    if input.paid_only == Some(true) {
        if input.shipped.is_some() || input.sellable_total.is_some() {
            return Err(blocked());
        }
        return repo::load(&mut tx, id)
            .await
            .map_err(db)?
            .filter(|q| q.paid)
            .map(|q| q.view(""))
            .ok_or_else(blocked);
    }
    if input.shipped.is_some() || input.sellable_total.is_some() {
        repo::lock_payment(&mut tx, id).await.map_err(db)?;
        let q = repo::load(&mut tx, id)
            .await
            .map_err(db)?
            .filter(|q| q.paid)
            .ok_or_else(blocked)?;
        if repo::pending(&mut tx, id).await.map_err(db)? {
            return Err(blocked());
        }
        let (shipped, total) = match (input.shipped, input.sellable_total) {
            // Keep historical classification and exact replays. New handoffs
            // must use the audited fulfillment operation.
            (Some(value), None) if q.shipped.is_none() || q.shipped == Some(value) => {
                (value, q.restocked)
            }
            (None, Some(n))
                if q.shipped == Some(true)
                    && q.refunded > 0
                    && n >= q.restocked
                    && n <= q.quantity =>
            {
                (true, n)
            }
            _ => return Err(blocked()),
        };
        repo::inventory(&mut tx, id, shipped, total)
            .await
            .map_err(db)?;
        let result = repo::load(&mut tx, id)
            .await
            .map_err(db)?
            .ok_or_else(blocked)?;
        tx.commit().await.map_err(db)?;
        return Ok(result.view(""));
    }
    // A demo launch never authorizes external payment processing.
    if crate::onboarding::repository::guided(&mut tx, c.business)
        .await
        .map_err(db)?
    {
        return Err(blocked());
    }
    let existing = repo::load(&mut tx, id).await.map_err(db)?;
    if let Some(q) = &existing {
        if q.paid {
            return Ok(q.view(""));
        }
    }
    crate::controls::allow(crate::controls::Action::Checkout).await?;
    let account = repo::ready(&mut tx, c.business)
        .await
        .map_err(db)?
        .ok_or_else(blocked)?;
    let mut q = if let Some(q) = existing {
        q
    } else {
        let item = repo::item(&mut tx, c.business, id)
            .await
            .map_err(db)?
            .ok_or_else(blocked)?;
        let q = quote(&item, id, account.clone())?;
        repo::reserve(&mut tx, c.business, &item, &q)
            .await
            .map_err(db)?;
        q
    };
    if q.account != account || q.released {
        return Err(blocked());
    }
    tx.commit().await.map_err(db)?;
    if q.session_id.is_none() {
        // Never create a new payable link for an elapsed or unknown hold.
        if !q.fresh {
            return Err(blocked());
        }
        let created = fetch(&q, provider).await?;
        let sid = super::replay::id(&created["id"], "cs_test_").ok_or_else(unavailable)?;
        // Save the binding before the next remote call, even if the reservation
        // aged out during creation. A cached create response cannot authorize release.
        let mut tx = repo::owner(pool, c)
            .await
            .map_err(db)?
            .ok_or_else(blocked)?;
        repo::bind(&mut tx, id, sid).await.map_err(db)?;
        q = repo::load(&mut tx, id)
            .await
            .map_err(db)?
            .ok_or_else(blocked)?;
        if q.session_id.as_deref() != Some(sid) || q.released || q.account != account {
            return Err(blocked());
        }
        tx.commit().await.map_err(db)?;
    }
    let s = recover_session(pool, &q, provider).await?;
    if s["status"] == "expired" || !q.fresh {
        return Err(blocked());
    }
    let mut tx = repo::owner(pool, c)
        .await
        .map_err(db)?
        .ok_or_else(blocked)?;
    let latest = repo::load(&mut tx, id)
        .await
        .map_err(db)?
        .ok_or_else(blocked)?;
    if latest.released
        || !latest.fresh
        || latest.session_id != q.session_id
        || repo::ready(&mut tx, c.business).await.map_err(db)?.as_ref() != Some(&account)
    {
        return Err(blocked());
    }
    tx.commit().await.map_err(db)?;
    if latest.paid || s["status"] == "complete" {
        return Ok(latest.view(""));
    }
    let url = s["url"]
        .as_str()
        .filter(|v| s["status"] == "open" && v.starts_with("https://checkout.stripe.com/"))
        .ok_or_else(blocked)?;
    Ok(latest.view(url))
}
pub(super) async fn recover_session(
    pool: &PgPool,
    q: &Quote,
    provider: &impl Sessions,
) -> ApiResult<Value> {
    let sid = q.session_id.as_deref().ok_or_else(unavailable)?;
    let mut s = fetch(q, provider).await?;
    if !q.fresh && s["status"] == "open" {
        let _ = provider
            .request(&[
                "post",
                &format!("/v1/checkout/sessions/{sid}/expire"),
                "--stripe-account",
                &q.account,
                "-i",
                &format!("expire-{sid}"),
            ])
            .await;
        s = fetch(q, provider).await?;
        if s["status"] == "open" {
            return Err(unavailable());
        }
    }
    if s["status"] == "expired" {
        if s["payment_status"] != "unpaid" {
            return Err(unavailable());
        }
        repo::release(pool, q).await.map_err(db)?;
    }
    Ok(s)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checkout_requires_unchanged_published_review() {
        let mut item = repo::Item {
            review: Some(sqlx::types::Json(
                serde_json::from_value(json!({
                    "store":"cedar","sku":"CANDLE","name":"Cedar","currency":"USD",
                    "unit_price_minor":1800,"quantity":2,"subtotal":3600,"discount":100,
                    "shipping":300,"tax":150,"total":3950
                }))
                .unwrap(),
            )),
            variant: Some("CANDLE".into()),
            published: Some(true),
            name: "Cedar".into(),
            product_id: Uuid::new_v4(),
            price: 1800,
            quantity: 2,
            available: 2,
            discount: 100,
            shipping: 300,
            tax: 150,
            rate: 100,
        };
        let price = |item: &repo::Item| quote(item, Uuid::new_v4(), "acct_demo".into());
        let approved = price(&item).ok().unwrap();
        assert_eq!((approved.total(), approved.fee), (3950, 35));
        item.tax += 1;
        assert!(price(&item).is_err());
        item.shipping -= 1;
        assert!(price(&item).is_err());
        item.tax -= 1;
        item.shipping += 1;
        item.published = Some(false);
        assert!(price(&item).is_err());
        item.published = Some(true);
        item.review = None;
        assert!(price(&item).is_err());
    }

    #[test]
    fn rounding_is_once_per_order_and_never_on_shipping_or_tax() {
        let mut item = repo::Item {
            product_id: Uuid::new_v4(),
            review: None,
            variant: None,
            published: None,
            name: "Demo".into(),
            price: 300,
            quantity: 2,
            available: 2,
            discount: 101,
            shipping: 1000,
            tax: 200,
            rate: 10,
        };
        let price = |i: &repo::Item| quote(i, Uuid::new_v4(), "acct_demo".into());
        assert_eq!(price(&item).ok().map(|q| q.fee), Some(0));
        item.discount = 100;
        assert_eq!(price(&item).ok().map(|q| q.fee), Some(1));
        item.discount = 600;
        assert!(price(&item).is_err());
        item.price = i32::MAX;
        assert!(price(&item).is_err());
    }
}

#[cfg(test)]
#[path = "cart_tests.rs"]
mod cart_tests;

#[cfg(test)]
#[path = "reservation_tests.rs"]
mod reservation_tests;
