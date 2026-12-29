use super::{
    repository as repo,
    service::{begin, verified, Failure},
};
use crate::tenancy::{allowed, Context};
use base64::{engine::general_purpose::STANDARD, Engine};
use sqlx::PgPool;
use uuid::Uuid;

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Command {
    pub id: Uuid,
    pub action: String,
    pub brief: String,
    pub image: String,
    pub mime: String,
    pub name: String,
    pub description: String,
    pub price: i32,
    pub stock: i32,
}
#[derive(serde::Serialize, sqlx::FromRow)]
pub struct Draft {
    id: Uuid,
    brief: String,
    generator: String,
    suggestion: String,
    status: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    approved_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    price: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    stock: Option<i32>,
    used: i32,
}

// Quarantine in memory. Without a malware provider only an exact, reviewed PNG is trusted.
// No arbitrary user bytes reach storage, an image decoder or a model in this lab.
fn checked(c: &Command) -> Result<Vec<u8>, Failure> {
    if c.mime != "image/png"
        || c.image.len() > 349528
        || c.brief.chars().count() > 500
        || c.brief.contains('\0')
    {
        return Err(Failure::Invalid);
    }
    let bytes = STANDARD.decode(&c.image).map_err(|_| Failure::Invalid)?;
    if bytes.as_slice() != include_bytes!("../../local/candle.png") {
        return Err(Failure::Invalid);
    }
    Ok(bytes)
}
fn suggest(_brief: &str) -> &'static str {
    "A candle in a glass container."
}

pub async fn apply(
    pool: &PgPool,
    ctx: &Context,
    command: Option<Command>,
) -> Result<Draft, Failure> {
    verified(&ctx.subject)?;
    let b = ctx.business;
    let (mut tx, actor) = begin(pool, &ctx.subject, b).await?;
    for action in [
        "ownership.manage",
        "catalog.edit",
        "catalog.price",
        "inventory.adjust",
    ] {
        if !allowed(&mut tx, &ctx.subject, b, action).await? {
            return Err(Failure::Denied);
        }
    }
    let s = repo::session(&mut tx, b).await?.ok_or(Failure::Missing)?;
    let id = command.as_ref().map(|c| c.id);
    let prior = repo::draft(&mut tx, b, id).await?;
    let Some(c) = command else {
        return prior.ok_or(Failure::Missing);
    };
    let generating = matches!(c.action.as_str(), "generate" | "manual");
    if generating {
        let bytes = checked(&c)?;
        if let Some(d) = prior {
            return if d.brief == c.brief && (d.generator == "manual") == (c.action == "manual") {
                Ok(d)
            } else {
                Err(Failure::Conflict)
            };
        }
        if s.current_step != "catalog" {
            return Err(Failure::Conflict);
        }
        let suggestion = if c.action == "manual" {
            ""
        } else {
            if !repo::reserve(&mut tx, b, actor).await? {
                return Err(Failure::Limited);
            }
            suggest(&c.brief)
        };
        repo::save_draft(&mut tx, b, actor, &c, &bytes, suggestion).await?;
    } else {
        let d = prior.ok_or(Failure::Missing)?;
        if d.status == "published"
            && c.action == "publish"
            && d.approved_name.as_ref() == Some(&c.name)
            && d.description.as_ref() == Some(&c.description)
            && d.price == Some(c.price)
            && d.stock == Some(c.stock)
        {
            return Ok(d);
        }
        if d.status == "rejected" && c.action == "reject" {
            return Ok(d);
        }
        if s.current_step != "catalog" || d.status != "draft" {
            return Err(Failure::Conflict);
        }
        match c.action.as_str() {
            "reject" => repo::decide(&mut tx, b, &c, None).await?,
            "publish" => {
                if c.name.trim().is_empty()
                    || c.name.chars().count() > 100
                    || c.description.trim().is_empty()
                    || c.description.chars().count() > 1000
                    || c.name
                        .chars()
                        .chain(c.description.chars())
                        .any(char::is_control)
                    || c.price <= 0
                    || c.stock < 0
                {
                    return Err(Failure::Invalid);
                }
                let product =
                    crate::catalog::publish_first(&mut tx, ctx, c.id, &c.name, c.price).await?;
                repo::decide(&mut tx, b, &c, Some(product)).await?;
                repo::event(&mut tx, b, ctx.request_id, "catalog", 3).await?;
            }
            _ => return Err(Failure::Invalid),
        }
    }
    let result = repo::draft(&mut tx, b, id).await?.ok_or(Failure::Missing)?;
    tx.commit().await?;
    Ok(result)
}
