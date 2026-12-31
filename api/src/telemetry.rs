//! Per-request timing. Nested stages are exclusive: e.g. Firebase network
//! time is subtracted from identity verification, and policy from transaction.
use sha2::{Digest, Sha256};
use sqlx::{PgPool, Postgres, Transaction};
use std::{cell::RefCell, sync::LazyLock, time::Instant};
use uuid::Uuid;

tokio::task_local! { pub(crate) static TRACE: RefCell<Trace>; }

#[derive(Clone, Copy)]
pub enum Stage {
    Handler,
    Identity,
    External,
    Pool,
    Database,
    Policy,
}
use Stage::*;

pub struct Trace {
    current: Stage,
    since: Instant,
    micros: [u64; 6],
    actor: Option<String>,
    tenant: Option<String>,
    business_id: Option<Uuid>,
    business_name: Option<String>,
    retry: Option<String>,
    delegator: Option<String>,
    role: Option<&'static str>,
    action: Option<&'static str>,
    target: Option<String>,
    failure: Option<&'static str>,
    in_use: u32,
    capacity: u32,
}

impl Default for Trace {
    fn default() -> Self {
        Self {
            current: Handler,
            since: Instant::now(),
            micros: [0; 6],
            actor: None,
            tenant: None,
            business_id: None,
            business_name: None,
            retry: None,
            delegator: None,
            role: None,
            action: None,
            target: None,
            failure: None,
            in_use: 0,
            capacity: 0,
        }
    }
}
fn update(f: impl FnOnce(&mut Trace)) {
    let _ = TRACE.try_with(|t| f(&mut t.borrow_mut()));
}
fn switch(stage: Stage) -> Stage {
    let mut old = Handler;
    update(|t| {
        let now = Instant::now();
        old = t.current;
        t.micros[old as usize] += now.duration_since(t.since).as_micros() as u64;
        t.since = now;
        t.current = stage;
    });
    old
}
pub struct Timer(Stage);
impl Drop for Timer {
    fn drop(&mut self) {
        switch(self.0);
    }
}
#[must_use]
pub fn stage(s: Stage) -> Timer {
    Timer(switch(s))
}

pub async fn begin(pool: &PgPool) -> sqlx::Result<Transaction<'static, Postgres>> {
    update(|t| {
        t.in_use = pool.size().saturating_sub(pool.num_idle() as u32);
        t.capacity = pool.options().get_max_connections();
    });
    switch(Pool);
    let conn = pool.acquire().await.inspect_err(|_| failure("pool"))?;
    switch(Database);
    Transaction::begin(conn, None).await
}

// Process-local references permit grouping within one run, never across restarts.
fn reference(kind: &str, value: &[u8]) -> String {
    static SALT: LazyLock<Uuid> = LazyLock::new(Uuid::new_v4);
    let digest = Sha256::new()
        .chain_update(SALT.as_bytes())
        .chain_update(kind)
        .chain_update(value)
        .finalize();
    format!("{:x}", digest)[..16].to_owned()
}
pub fn actor(provider: &str, uid: &str) {
    update(|t| t.actor = Some(reference(provider, uid.as_bytes())));
}
// Only call after verifying membership, a bound agent grant or committed onboarding.
pub fn tenant(id: Uuid, name: Option<String>) {
    update(|t| {
        t.tenant = Some(reference("tenant", id.as_bytes()));
        t.business_id = Some(id);
        t.business_name = name;
    });
}
pub fn policy(business: Uuid, name: Option<String>, role: Option<&str>, action: &'static str) {
    update(|t| {
        t.action = Some(action);
        t.role = match role {
            Some("owner") => Some("owner"),
            Some("admin") => Some("admin"),
            Some("catalog_only") => Some("catalog_only"),
            Some("employee") => Some("employee"),
            _ => None,
        };
        if t.role.is_some() {
            t.tenant = Some(reference("tenant", business.as_bytes()));
            t.business_id = Some(business);
            t.business_name = name;
        }
    });
}
pub fn agent(business: Uuid, grant: Uuid, owner: Uuid) {
    tenant(business, None);
    update(|t| {
        t.actor = Some(reference("grant", grant.as_bytes()));
        t.delegator = Some(reference("delegator", owner.as_bytes()));
        t.role = Some("agent");
        t.action = Some("description.draft");
    });
}
pub fn retry(key: Uuid) {
    update(|t| {
        let group = format!("{:?}/{:?}/{}", t.actor, t.tenant, key);
        t.retry = Some(reference("retry", group.as_bytes()));
    });
}
pub fn target(id: Uuid) {
    update(|t| t.target = Some(reference("target", id.as_bytes())));
}
pub fn failure(stage: &'static str) {
    update(|t| t.failure = Some(stage));
}

static RELEASE: LazyLock<String> = LazyLock::new(|| {
    std::env::var("OEM_RELEASE")
        .ok()
        .filter(|v| {
            !v.is_empty()
                && v.len() <= 48
                && v.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
        })
        .unwrap_or_else(|| env!("CARGO_PKG_VERSION").to_string())
});
static ENVIRONMENT: LazyLock<&str> = LazyLock::new(|| match std::env::var("APP_ENV").as_deref() {
    Ok("local") => "local",
    Ok("staging") => "staging",
    Ok("production") => "production",
    _ => "unknown",
});

pub fn finish(id: Uuid, method: &str, route: &str, status: u16, code: &str, start: Instant) {
    switch(Handler);
    let method = match method {
        "GET" | "HEAD" | "POST" | "PATCH" | "DELETE" | "PUT" | "OPTIONS" => method,
        _ => "OTHER",
    };
    update(|t| {
        let elapsed_us = start.elapsed().as_micros() as u64;
        let [handler, identity, external, pool, database, policy] = t.micros;
        let outcome = match status {
            500.. => "fault",
            401 | 403 => "denied",
            429 => "limited",
            400.. => "rejected",
            _ => "ok",
        };
        let stage = t.failure.unwrap_or(match status {
            401 => "identity",
            403 | 429 => "policy",
            404 if route == "unmatched" => "routing",
            405 => "routing",
            404 | 409 => "resource",
            400..=499 => "input",
            500.. if database > 0 => "database",
            500.. => "handler",
            _ => "complete",
        });
        let release = RELEASE.as_str();
        let environment = *ENVIRONMENT;
        tracing::info!(request_id=%id,method,route,status,code,stage,outcome,environment,release,
 elapsed_ms=elapsed_us/1000,elapsed_us,identity_us=identity,external_us=external,pool_us=pool,
 transaction_us=database,policy_us=policy,handler_us=handler,pool_in_use=t.in_use,pool_max=t.capacity,
 action=t.action,role=t.role,"HTTP request");
        #[cfg(unix)]
        if *ENVIRONMENT == "local" && OUTPUT.is_some() {
            let event = serde_json::json!({
 "at":std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_millis() as u64,
 "id":id,"method":method,"route":route,"status":status,"code":code,"stage":stage,"outcome":outcome,
 "release":release,"environment":environment,"us":elapsed_us,
 "parts":{"handler":handler,"identity":identity,"external":external,"pool":pool,"transaction":database,"policy":policy},
 "busy":t.in_use,"capacity":t.capacity,"actor":t.actor,"tenant":t.tenant,"role":t.role,
 "business_id":t.business_id,"business_name":t.business_name,
 "action":t.action,"target":t.target,"retry":t.retry,"delegator":t.delegator,
 "dropped":DROPS.load(std::sync::atomic::Ordering::Relaxed)});
            if let Some((socket, path)) = OUTPUT.as_ref() {
                if socket.send_to(event.to_string().as_bytes(), path).is_err() {
                    let n = DROPS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
                    if n.is_power_of_two() {
                        tracing::warn!(dropped = n, "diagnostics sink unavailable");
                    }
                }
            }
        }
    });
}
#[cfg(unix)]
static DROPS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
#[cfg(unix)]
static OUTPUT: LazyLock<Option<(std::os::unix::net::UnixDatagram, std::path::PathBuf)>> =
    LazyLock::new(|| {
        let path = std::path::PathBuf::from(std::env::var_os("OEM_DIAGNOSTICS_SOCKET")?);
        if !path.is_absolute() {
            return None;
        }
        let socket = std::os::unix::net::UnixDatagram::unbound().ok()?;
        socket.set_nonblocking(true).ok()?;
        Some((socket, path))
    });
