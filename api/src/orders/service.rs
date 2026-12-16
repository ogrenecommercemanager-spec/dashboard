use super::repository;
use crate::tenancy::{self, Context};
use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use uuid::Uuid;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Draft {
    items: Vec<Line>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Line {
    pub product_id: Uuid,
    pub quantity: i32,
}

#[derive(sqlx::FromRow, Serialize)]
pub struct Snapshot {
    product_id: Uuid,
    name: String,
    slug: String,
    quantity: i32,
    unit_price_minor: i32,
    currency: String,
}
#[derive(Serialize)]
pub struct Order {
    id: Uuid,
    status: &'static str,
    items: Vec<Snapshot>,
}

pub enum Failure {
    Invalid,
    Forbidden,
    Unavailable,
    Conflict,
    Database,
}
impl From<sqlx::Error> for Failure {
    fn from(_: sqlx::Error) -> Self {
        Self::Database
    }
}

pub async fn create(
    pool: &PgPool,
    ctx: &Context,
    key: Uuid,
    mut draft: Draft,
) -> Result<Order, Failure> {
    let lines = &mut draft.items;
    lines.sort_unstable_by_key(|line| line.product_id);
    if lines.is_empty()
        || lines.iter().any(|l| l.quantity <= 0)
        || lines
            .windows(2)
            .any(|pair| pair[0].product_id == pair[1].product_id)
    {
        return Err(Failure::Invalid);
    }
    let mut tx = crate::telemetry::begin(pool).await?;
    tenancy::set_context(&mut tx, &ctx.subject, ctx.business).await?;
    if !tenancy::allowed(&mut tx, &ctx.subject, ctx.business, "orders.draft").await? {
        return Err(Failure::Forbidden);
    }
    crate::telemetry::retry(key);
    let (id, fresh) = repository::claim(&mut tx, ctx, key).await?;
    if fresh {
        repository::snapshot(&mut tx, ctx.business, id, lines).await?;
    }
    let items = repository::lines(&mut tx, ctx.business, id).await?;
    // Compare only client inputs. A retry must never reprice a saved draft.
    if !items
        .iter()
        .map(|i| (i.product_id, i.quantity))
        .eq(lines.iter().map(|l| (l.product_id, l.quantity)))
    {
        return Err(if fresh {
            Failure::Unavailable
        } else {
            Failure::Conflict
        });
    }
    if fresh {
        if items
            .windows(2)
            .any(|pair| pair[0].currency != pair[1].currency)
        {
            return Err(Failure::Invalid);
        }
        repository::emit(&mut tx, ctx.business, id).await?;
    }
    tx.commit().await?;
    crate::telemetry::target(id);
    Ok(Order {
        id,
        status: "draft",
        items,
    })
}
