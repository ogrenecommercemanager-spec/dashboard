use super::{
    repository as repo,
    service::{begin, verified, Failure},
};
use crate::{
    storefronts::LocalProvider,
    tenancy::{allowed, Context},
};
use sqlx::PgPool;

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    pub action: String,
    pub legal: bool,
    pub contact: String,
    pub tax: bool,
    pub shipping: i32,
}
#[derive(serde::Serialize, sqlx::FromRow, Default)]
pub struct Checklist {
    legal: bool,
    contact: String,
    tax: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    shipping: Option<i32>,
    stripe: bool,
    inventory: bool,
    domain: String,
    preview: bool,
    launched: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    rehearsal_payment: Option<uuid::Uuid>,
    #[serde(skip_serializing_if = "Option::is_none")]
    preview_request: Option<uuid::Uuid>,
    #[serde(skip_serializing_if = "Option::is_none")]
    preview_attempts: Option<i32>,
    #[sqlx(default)]
    tls: bool,
    #[sqlx(default)]
    smoke: bool,
    #[sqlx(default)]
    ready: bool,
}
impl Checklist {
    fn eligible(&self) -> bool {
        self.legal
            && self.contact.contains('@')
            && self.tax
            && self.shipping.is_some_and(|s| s >= 0)
            && self.stripe
            && self.inventory
            && !self.domain.is_empty()
            && self.preview
            && self.tls
            && self.smoke
    }
}
#[derive(serde::Deserialize)]
struct Facts {
    tls: bool,
    smoke: bool,
}
pub async fn check(
    pool: &PgPool,
    ctx: &Context,
    provider: Option<LocalProvider>,
    input: Settings,
) -> Result<Checklist, Failure> {
    verified(&ctx.subject)?;
    let b = ctx.business;
    let (mut tx, _) = begin(pool, &ctx.subject, b).await?;
    if !allowed(&mut tx, &ctx.subject, b, "ownership.manage").await? {
        return Err(Failure::Denied);
    }
    let session = repo::session(&mut tx, b).await?.ok_or(Failure::Missing)?;
    if !matches!(
        session.current_step.as_str(),
        "launch" | "pilot" | "rehearsed"
    ) {
        return Err(Failure::Conflict);
    }
    match input.action.as_str() {
        "save" => {
            if input.shipping < 0
                || input.contact.len() > 254
                || !input
                    .contact
                    .split_once('@')
                    .is_some_and(|(u, h)| !u.is_empty() && h.ends_with(".test") && !h.contains('@'))
                || input.contact.chars().any(char::is_whitespace)
            {
                return Err(Failure::Invalid);
            }
            repo::settings(&mut tx, b, &input).await?;
        }
        "inspect" | "launch" | "checkout" | "rehearse" => (),
        _ => return Err(Failure::Invalid),
    }
    let mut view = repo::checklist(&mut tx, b).await?;
    if let Some(p) = &provider {
        let client = reqwest::Client::builder()
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(std::time::Duration::from_secs(3))
            .build()
            .map_err(|_| Failure::Denied)?;
        if let Ok(response) = client
            .post(format!("http://127.0.0.1:{}/check", p.adapter_port))
            .bearer_auth(p.capability)
            .json(&serde_json::json!({"business":b,"host":view.domain}))
            .send()
            .await
            .and_then(|r| r.error_for_status())
        {
            if let Ok(f) = response.json::<Facts>().await {
                view.tls = f.tls;
                view.smoke = f.smoke;
            }
        }
    }
    view.ready = view.eligible();
    if input.action == "launch" {
        if !view.ready {
            return Err(Failure::Conflict);
        }
        repo::launch(&mut tx, b, ctx.request_id).await?;
        view.launched = true;
    }
    if input.action == "checkout" && !(view.ready && view.launched) {
        return Err(Failure::Conflict);
    }
    if input.action == "rehearse" && view.rehearsal_payment.is_none() {
        if !view.ready
            || !view.launched
            || ctx.subject.provider != "firebase-emulator"
            || session.current_step != "pilot"
        {
            return Err(Failure::Conflict);
        }
        let p = provider.ok_or(Failure::Denied)?;
        let (order, price) = repo::first_item(&mut tx, b).await?;
        let amount = price
            .checked_add(view.shipping.ok_or(Failure::Conflict)?)
            .ok_or(Failure::Invalid)?;
        #[derive(serde::Deserialize)]
        struct Receipt {
            business: uuid::Uuid,
            order: uuid::Uuid,
            payment: uuid::Uuid,
            amount: i32,
        }
        let receipt = reqwest::Client::builder()
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(std::time::Duration::from_secs(3))
            .build()
            .map_err(|_| Failure::Denied)?
            .post(format!("http://127.0.0.1:{}/rehearse", p.adapter_port))
            .bearer_auth(p.capability)
            .json(&serde_json::json!({"business":b,"order":order,"amount":amount}))
            .send()
            .await
            .and_then(|r| r.error_for_status())
            .map_err(|_| Failure::Conflict)?
            .json::<Receipt>()
            .await
            .map_err(|_| Failure::Conflict)?;
        if receipt.business != b
            || receipt.order != order
            || receipt.amount != amount
            || receipt.payment.is_nil()
        {
            return Err(Failure::Conflict);
        }
        repo::save_rehearsal(&mut tx, b, order, receipt.payment, amount, ctx.request_id).await?;
        view.rehearsal_payment = Some(receipt.payment);
    }
    tx.commit().await?;
    Ok(view)
}

#[test]
fn each_gate_blocks() {
    let ready = || Checklist {
        legal: true,
        contact: "owner@shop.test".into(),
        tax: true,
        shipping: Some(0),
        stripe: true,
        inventory: true,
        domain: "shop.test".into(),
        preview: true,
        tls: true,
        smoke: true,
        ..Default::default()
    };
    assert!(ready().eligible());
    for i in 0..10 {
        let mut c = ready();
        match i {
            0 => c.legal = false,
            1 => c.contact.clear(),
            2 => c.tax = false,
            3 => c.shipping = None,
            4 => c.stripe = false,
            5 => c.inventory = false,
            6 => c.domain.clear(),
            7 => c.preview = false,
            8 => c.tls = false,
            _ => c.smoke = false,
        }
        assert!(!c.eligible());
    }
}
