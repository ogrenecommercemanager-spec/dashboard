use super::repository::{self, Product};
use sqlx::PgPool;
use uuid::Uuid;

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Page {
    limit: Option<u16>,
    cursor: Option<Uuid>,
}

pub async fn list(
    pool: &PgPool,
    subject: &crate::tenancy::Identity,
    business: Uuid,
    page: Page,
) -> Result<(Vec<Product>, Option<Uuid>), Failure> {
    let limit = usize::from(page.limit.unwrap_or(25));
    if !(1..=100).contains(&limit) {
        return Err(Failure::Invalid);
    }
    let mut tx = crate::telemetry::begin(pool).await?;
    crate::tenancy::set_context(&mut tx, subject, business).await?;
    if !crate::tenancy::allowed(&mut tx, subject, business, "catalog.edit").await? {
        tx.rollback().await?;
        return Err(Failure::Forbidden);
    }
    let mut products =
        repository::products(&mut tx, business, page.cursor, (limit + 1) as i64).await?;
    tx.commit().await?;
    let next = if products.len() > limit {
        products.truncate(limit);
        Some(products[limit - 1].id)
    } else {
        None
    };
    Ok((products, next))
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Changes {
    #[serde(default, deserialize_with = "present")]
    pub name: Option<String>,
    #[serde(default, deserialize_with = "present")]
    pub slug: Option<String>,
    #[serde(default, deserialize_with = "price")]
    pub unit_price_minor: Option<i32>,
    #[serde(default, deserialize_with = "version")]
    pub expected_version: Option<Uuid>,
}

fn version<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<Uuid>, D::Error> {
    <Uuid as serde::Deserialize>::deserialize(d).map(Some)
}

fn price<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<i32>, D::Error> {
    <i32 as serde::Deserialize>::deserialize(d).map(Some)
}
// A missing PATCH field is unchanged. Explicit null is invalid.
fn present<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<String>, D::Error> {
    <String as serde::Deserialize>::deserialize(d).map(Some)
}

pub enum Failure {
    Invalid,
    Forbidden,
    Missing,
    Duplicate,
    Conflict,
    ProductConflict,
    Database,
}
impl From<sqlx::Error> for Failure {
    fn from(_: sqlx::Error) -> Self {
        Self::Database
    }
}

pub async fn save(
    pool: &PgPool,
    subject: &crate::tenancy::Identity,
    business: Uuid,
    id: Option<Uuid>,
    mut input: Changes,
    request_id: Uuid,
) -> Result<Product, Failure> {
    input.name = input.name.map(|s| s.trim().to_owned());
    if input.unit_price_minor.is_some_and(|v| v < 0)
        || (input.name.is_none() && input.slug.is_none() && input.unit_price_minor.is_none())
        || (id.is_none() && (input.name.is_none() || input.slug.is_none()))
        || input
            .name
            .as_ref()
            .is_some_and(|s| s.is_empty() || s.contains('\0'))
        || input.slug.as_ref().is_some_and(|s| {
            s.split('-').any(|part| {
                part.is_empty()
                    || !part
                        .bytes()
                        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
            })
        })
    {
        return Err(Failure::Invalid);
    }
    let mut tx = crate::telemetry::begin(pool).await?;
    crate::tenancy::set_context(&mut tx, subject, business).await?;
    if !crate::tenancy::allowed(&mut tx, subject, business, "catalog.edit").await? {
        return Err(Failure::Forbidden);
    }
    if input.unit_price_minor.is_some()
        && !crate::tenancy::allowed(&mut tx, subject, business, "catalog.price").await?
    {
        return Err(Failure::Forbidden);
    }
    if let Some(expected) = input.expected_version {
        let product_id = id.ok_or(Failure::Invalid)?;
        let current = repository::lock_version(&mut tx, business, product_id)
            .await?
            .ok_or(Failure::Missing)?;
        if expected != current {
            return Err(Failure::ProductConflict);
        }
    }
    let product = repository::save(&mut tx, business, id, &input)
        .await
        .map_err(|e| {
            if e.as_database_error().and_then(|e| e.constraint())
                == Some("products_business_id_slug_key")
            {
                Failure::Duplicate
            } else {
                Failure::Database
            }
        })?
        .ok_or(Failure::Missing)?;
    let action = if id.is_some() {
        "product.updated"
    } else {
        "product.created"
    };
    repository::audit(&mut tx, business, product.id, action, request_id).await?;
    tx.commit().await?;
    crate::telemetry::target(product.id);
    Ok(product)
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Listing {
    store: String,
    sku: String,
}

pub async fn listing(pool: &PgPool, input: Listing) -> Result<repository::PublicProduct, Failure> {
    if [&input.store, &input.sku]
        .iter()
        .any(|s| !(1..=64).contains(&s.chars().count()))
    {
        return Err(Failure::Invalid);
    }
    repository::public_product(pool, &input.store, &input.sku)
        .await?
        .ok_or(Failure::Missing)
}

#[derive(serde::Serialize)]
pub struct Inventory {
    version: Uuid,
    available: i32,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Adjustment {
    version: Uuid,
    available: i32,
    delta: i32,
}

pub async fn inventory(
    pool: &PgPool,
    ctx: &crate::tenancy::Context,
    id: Uuid,
    change: Option<Adjustment>,
) -> Result<Inventory, Failure> {
    let mut tx = crate::telemetry::begin(pool).await?;
    crate::tenancy::set_context(&mut tx, &ctx.subject, ctx.business).await?;
    if !crate::tenancy::allowed(&mut tx, &ctx.subject, ctx.business, "inventory.adjust").await? {
        return Err(Failure::Forbidden);
    }
    if let Some(input) = &change {
        if input.available < 0 || input.delta == 0 || input.delta == i32::MIN {
            return Err(Failure::Invalid);
        }
        repository::lock_stock(&mut tx, ctx.business, ctx.request_id).await?;
    }
    let current = repository::stock(&mut tx, ctx.business, id)
        .await?
        .ok_or(Failure::Missing)?;
    let available = i32::try_from(i64::from(current.stock) - current.committed)
        .map_err(|_| Failure::Database)?;
    if available < 0 {
        return Err(Failure::Database);
    }
    let mut result = Inventory {
        version: current.version,
        available,
    };
    if let Some(input) = change {
        if input.version != current.version || input.available != available {
            return Err(Failure::Conflict);
        }
        let stock = current
            .stock
            .checked_add(input.delta)
            .ok_or(Failure::Invalid)?;
        if i64::from(stock) < current.committed {
            return Err(Failure::Invalid);
        }
        result.version = repository::set_stock(&mut tx, ctx.business, id, current.version, stock)
            .await?
            .ok_or(Failure::Conflict)?;
        result.available += input.delta;
    }
    tx.commit().await?;
    Ok(result)
}

// The onboarding service owns the transaction so publication and step advance commit together.
pub(crate) async fn publish_first(
    db: &mut sqlx::PgConnection,
    ctx: &crate::tenancy::Context,
    draft: Uuid,
    name: &str,
    price: i32,
) -> sqlx::Result<Uuid> {
    let input = Changes {
        name: Some(name.into()),
        slug: Some(format!("first-{draft}")),
        unit_price_minor: Some(price),
        expected_version: None,
    };
    let product = repository::save(db, ctx.business, None, &input)
        .await?
        .ok_or(sqlx::Error::RowNotFound)?;
    repository::audit(
        db,
        ctx.business,
        product.id,
        "product.created",
        ctx.request_id,
    )
    .await?;
    Ok(product.id)
}
