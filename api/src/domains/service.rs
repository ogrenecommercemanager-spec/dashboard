use super::{
    model::{Command, Facts},
    repository,
    Failure::{self, *},
};
use crate::{
    storefronts::LocalProvider,
    tenancy::{self, Context},
};
use serde_json::{json, Value};
use sqlx::PgPool;
use std::time::Duration;

fn normalized(input: &str) -> Result<String, Failure> {
    let name = input.trim().trim_end_matches('.').to_ascii_lowercase();
    let labels: Vec<_> = name.split('.').collect();
    if !(2..=3).contains(&labels.len())
        || !name.ends_with(".test")
        || labels.iter().any(|s| {
            s.is_empty()
                || s.len() > 63
                || s.starts_with('-')
                || s.ends_with('-')
                || !s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
        })
    {
        return Err(Invalid);
    }
    Ok(name)
}
pub(super) async fn run(
    pool: &PgPool,
    ctx: &Context,
    provider: Option<LocalProvider>,
    mut c: Command,
) -> Result<Value, Failure> {
    let mut tx = pool.begin().await?;
    tenancy::set_context(&mut tx, &ctx.subject, ctx.business).await?;
    if !tenancy::allowed(&mut tx, &ctx.subject, ctx.business, "domains.manage").await? {
        return Err(Forbidden);
    }
    let p = provider.ok_or(Unavailable)?;
    c.hostname = normalized(&c.hostname)?;
    let mut primary = repository::lock(&mut tx, ctx.business)
        .await?
        .ok_or(Conflict)?;
    let mut records = repository::load(&mut tx, ctx.business).await?;
    let host = &c.hostname;
    let mut d = records.remove(host).unwrap_or_default();
    if c.action == "sync" && !d.managed && !d.verified && d.transfer.is_empty() {
        return Err(Conflict);
    }
    if c.action == "disconnect" && d.challenge.is_empty() {
        return Err(Conflict);
    }
    let client = reqwest::Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(3))
        .build()
        .map_err(|_| Unavailable)?;
    let post = |path: &str| {
        client
            .post(format!("http://127.0.0.1:{}/{}", p.adapter_port, path))
            .bearer_auth(p.capability)
    };
    let f: Facts = post("facts")
        .json(
            &json!({"business":ctx.business,"host":host,"managed":d.managed,"action":c.action,
        "challenge":d.challenge,"transfer_request":d.transfer_request}),
        )
        .send()
        .await
        .map_err(|_| Unavailable)?
        .error_for_status()
        .map_err(|_| Unavailable)?
        .json()
        .await
        .map_err(|_| Unavailable)?;
    if f.day < 1 {
        return Err(Unavailable);
    }
    let taken = records
        .values()
        .any(|r| r.managed || r.pending || r.paid_until > f.day);
    if c.action != "inspect" {
        if c.action == "alias" && (primary.is_none() || primary.as_ref() == Some(host)) {
            return Err(Conflict);
        }
        d.change(&c, &f, taken)?;
        if c.action == "activate" {
            primary = Some(host.clone())
        }
        if !d.routed && primary.as_ref() == Some(host) {
            primary = None
        }
        d.ledger.push(
            json!({"registrant":ctx.business,"actor":ctx.subject.uid,"request":ctx.request_id,"day":f.day,"action":c.action}),
        );
        repository::save(
            &mut tx,
            ctx.business,
            host,
            &d,
            d.managed || d.pending || d.verified,
            primary.as_deref(),
        )
        .await?;
    }
    tx.commit().await?;
    let q = d.quote.as_ref();
    let view = json!({"hostname":host,"primary_domain":primary.as_deref().unwrap_or(""),"challenge":d.challenge,
        "status":d.status,"manager":if d.managed {"OEM"} else {"Business"},
        "quote_id":q.map(|q|q.id.to_string()).unwrap_or_default(),
        "operation":q.map_or("",|q|q.operation.as_str()),"transfer":d.transfer,
        "price_minor":q.map_or(0,|q|q.price),"contribution_minor":q.map_or(0,|q|q.excess()),
        "renewal_minor":q.map_or(d.renewal,|q|q.renewal),"expiry_day":d.expiry,"action_day":d.deadline(),
        "tls_day":d.tls,"premium":q.is_some_and(|q|q.premium),"verified":d.verified,"healthy":d.healthy(f.day) && f.https});
    records.insert(host.clone(), d);
    let routes: Vec<_> = records
        .iter()
        .filter(|(_, r)| r.routed && r.healthy(f.day))
        .map(|(h, _)| h)
        .collect();
    // Replaying inspect republishes a committed snapshot after adapter loss.
    post("publish")
        .json(
            &json!({"business":ctx.business,"primary":primary,"routes":routes,
        "domains":records,"day":f.day}),
        )
        .send()
        .await
        .map_err(|_| Unavailable)?
        .error_for_status()
        .map_err(|_| Unavailable)?;
    Ok(view)
}
