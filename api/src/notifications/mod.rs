//! Local one-shot notification worker. SMTP is limited to a local test inbox.
pub(crate) mod email;
pub(crate) mod push;
mod repository;
use serde_json::{json, Value};
use sqlx::PgPool;
use std::time::Duration;
use uuid::Uuid;

const MAX_ATTEMPTS: i32 = 4;
struct Job {
    business: Uuid,
    id: Uuid,
    channel: String,
    lease: Uuid,
    attempt: i32,
    safe_retry: bool,
}

#[derive(Clone, Copy)]
enum Outcome {
    Accepted,
    Suppressed,
    Transient,
    Permanent,
    Unknown,
}

trait Adapter {
    fn channel(&self) -> &str {
        "mock"
    }
    fn honors_key(&self, channel: &str) -> bool;
    async fn send(&self, job: &Job) -> Outcome;
}
struct Simulation<'a>(&'a PgPool);
impl Adapter for Simulation<'_> {
    fn honors_key(&self, channel: &str) -> bool {
        matches!(channel, "mock_email" | "mock_push")
    }
    async fn send(&self, job: &Job) -> Outcome {
        if !self.honors_key(&job.channel) {
            return Outcome::Permanent;
        }
        match repository::receipt(self.0, job).await {
            Ok(()) => Outcome::Accepted,
            Err(_) => Outcome::Unknown,
        }
    }
}

enum Claim {
    Idle,
    Review,
    Send(Job),
}
async fn claim(pool: &PgPool, business: Uuid, adapter: &impl Adapter) -> sqlx::Result<Claim> {
    let mut tx = repository::scoped(pool, business).await?;
    let Some(row) = repository::next(&mut tx, business, adapter.channel()).await? else {
        return Ok(Claim::Idle);
    };
    let safe_retry = adapter.honors_key(&row.channel);
    // A crash can happen on either side of provider acceptance.
    if row.expired && (!row.deduplicated || !safe_retry || row.attempts >= MAX_ATTEMPTS) {
        repository::park(&mut tx, row.id).await?;
        tx.commit().await?;
        return Ok(Claim::Review);
    }
    let lease = repository::lease(&mut tx, row.id, safe_retry).await?;
    tx.commit().await?;
    Ok(Claim::Send(Job {
        business,
        id: row.id,
        channel: row.channel,
        attempt: row.attempts + 1,
        lease,
        safe_retry,
    }))
}

async fn deliver(pool: &PgPool, job: Job, adapter: &impl Adapter) -> sqlx::Result<bool> {
    let outcome = tokio::time::timeout(Duration::from_secs(10), adapter.send(&job))
        .await
        .unwrap_or(Outcome::Unknown);
    let (state, reason, delay) = match outcome {
        Outcome::Accepted => ("sent", "accepted", 0),
        Outcome::Suppressed => ("suppressed", "ineligible", 0),
        Outcome::Permanent => ("dead_letter", "permanent", 0),
        Outcome::Unknown if !job.safe_retry || job.attempt >= MAX_ATTEMPTS => {
            ("review", "uncertain", 0)
        }
        Outcome::Transient if job.attempt >= MAX_ATTEMPTS => ("dead_letter", "exhausted", 0),
        Outcome::Unknown | Outcome::Transient => (
            "retry",
            if matches!(outcome, Outcome::Unknown) {
                "uncertain"
            } else {
                "transient"
            },
            [60, 300, 1800][(job.attempt - 1) as usize],
        ),
    };
    let saved = repository::finish(pool, &job, state, reason, delay).await?;
    tracing::info!(delivery=%job.id,attempt=job.attempt,channel=job.channel,state,saved,"notification delivery");
    Ok(saved)
}

async fn once(pool: &PgPool, business: Uuid, adapter: &impl Adapter) -> sqlx::Result<Value> {
    let expanded = if adapter.channel() == "ios" {
        repository::expand_push(pool, business).await?
    } else if adapter.channel() == "email" {
        repository::expand_email(pool, business).await?
    } else {
        repository::expand(pool, business).await?
    };
    let mut processed = 0;
    let mut stale = 0;
    for _ in 0..32 {
        match claim(pool, business, adapter).await? {
            Claim::Idle => break,
            Claim::Review => {}
            Claim::Send(job) => {
                if !deliver(pool, job, adapter).await? {
                    stale += 1
                }
            }
        }
        processed += 1;
    }
    Ok(
        json!({"simulation":adapter.channel()=="mock","created":expanded,"processed":processed,"stale":stale}),
    )
}

pub async fn command(pool: &PgPool, args: &[String]) -> Result<Value, Box<dyn std::error::Error>> {
    if !repository::worker(pool).await? {
        return Err("Dedicated notification_worker login required".into());
    }
    let args = args.iter().map(String::as_str).collect::<Vec<_>>();
    let usage = "Expected push-once BUSINESS or email-once BUSINESS or notify-once BUSINESS, notify-review BUSINESS or notify-repair BUSINESS DELIVERY CYCLE sent|not-sent TICKET";
    match args.as_slice() {
        ["push-once", business] => Ok(once(pool, business.parse()?, &push::Simulator(pool)).await?),
        ["email-once", business] => {
            Ok(once(pool, business.parse()?, &email::Smtp { pool, port: 1025 }).await?)
        }
        ["notify-once", business] => Ok(once(pool, business.parse()?, &Simulation(pool)).await?),
        ["notify-review", business] => {
            Ok(json!(repository::review(pool, business.parse()?).await?))
        }
        ["notify-repair", business, id, cycle, decision, ticket] => {
            if !matches!(*decision, "sent" | "not-sent")
                || !(1..=64).contains(&ticket.len())
                || !ticket
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b"-_".contains(&c))
            {
                return Err(usage.into());
            }
            let changed = repository::repair(
                pool,
                business.parse()?,
                id.parse()?,
                cycle.parse()?,
                *decision == "sent",
                &format!("manual-{decision}:{ticket}"),
            )
            .await?;
            if !changed {
                return Err("Delivery not parked in this cycle".into());
            }
            Ok(json!({"updated":true}))
        }
        _ => Err(usage.into()),
    }
}

#[cfg(test)]
pub(crate) mod tests;
