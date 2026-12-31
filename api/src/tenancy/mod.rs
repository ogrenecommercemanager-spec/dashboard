mod repository;
use crate::{
    error::{rejection, RequestId},
    firebase::Verifier,
    state::AppState,
};
use axum::{
    extract::FromRequestParts,
    http::{request::Parts, StatusCode},
    response::Response,
};
pub use repository::{restricted, set_context};
use uuid::Uuid;

pub(crate) struct Identity {
    pub uid: String,
    pub email: Option<String>,
    pub email_verified: bool,
    pub provider: &'static str,
    pub request_id: Uuid,
}
impl FromRequestParts<AppState> for Identity {
    type Rejection = Response;
    async fn from_request_parts(parts: &mut Parts, _: &AppState) -> Result<Self, Response> {
        let _timer = crate::telemetry::stage(crate::telemetry::Stage::Identity);
        let denied = || rejection(StatusCode::UNAUTHORIZED, "UNAUTHORIZED");
        let mut values = parts.headers.get_all("authorization").iter();
        let token = values
            .next()
            .and_then(|v| v.to_str().ok()?.strip_prefix("Bearer "))
            .ok_or_else(denied)?;
        if values.next().is_some() {
            return Err(denied());
        }
        let request_id = parts.extensions.get::<RequestId>().expect("trace layer").0;
        let (uid, provider, email, email_verified) = if let Some(verifier) =
            parts.extensions.get::<Verifier>()
        {
            let start = std::time::Instant::now();
            let result = verifier.verify(token).await;
            tracing::info!(%request_id,elapsed_ms=start.elapsed().as_millis() as u64,accepted=result.is_ok(),"identity verification");
            result.map_err(|e| match e {
                crate::firebase::Failure::Invalid => denied(),
                crate::firebase::Failure::Unavailable => {
                    crate::telemetry::failure("external");
                    rejection(StatusCode::SERVICE_UNAVAILABLE, "UNAVAILABLE")
                }
            })?
        } else {
            let name = match token {
                "fixture-a" => "owner-a",
                "fixture-b" => "owner-b",
                _ => return Err(denied()),
            };
            (name.to_owned(), "local", None, false)
        };
        crate::telemetry::actor(provider, &uid);
        Ok(Self {
            uid,
            email,
            email_verified,
            provider,
            request_id,
        })
    }
}
pub(crate) struct Context {
    pub subject: Identity,
    pub business: Uuid,
    pub request_id: Uuid,
}
impl FromRequestParts<AppState> for Context {
    type Rejection = Response;
    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, Response> {
        let subject = Identity::from_request_parts(parts, state).await?;
        let mut scopes = parts.headers.get_all("x-business-id").iter();
        let business = scopes
            .next()
            .filter(|_| scopes.next().is_none())
            .and_then(|v| v.to_str().ok()?.parse().ok())
            .ok_or_else(|| rejection(StatusCode::BAD_REQUEST, "INVALID_INPUT"))?;
        Ok(Self {
            request_id: subject.request_id,
            subject,
            business,
        })
    }
}

fn permits(role: &str, action: &str) -> bool {
    static POLICY: std::sync::LazyLock<std::collections::HashMap<String, Vec<String>>> =
        std::sync::LazyLock::new(|| {
            serde_json::from_str(include_str!("../team/policy-v1.json"))
                .expect("valid versioned role policy")
        });
    POLICY
        .get(role)
        .is_some_and(|actions| actions.iter().any(|a| a == action))
}
pub(crate) async fn allowed(
    db: &mut sqlx::PgConnection,
    identity: &Identity,
    business: Uuid,
    action: &'static str,
) -> sqlx::Result<bool> {
    let _timer = crate::telemetry::stage(crate::telemetry::Stage::Policy);
    let membership = repository::active_membership(db, identity, business).await?;
    let (role, name) = membership.unzip();
    crate::telemetry::policy(business, name.flatten(), role.as_deref(), action);
    Ok(role.is_some_and(|r| (identity.provider != "local" || r == "owner") && permits(&r, action)))
}
#[test]
fn limited_staff_permissions() {
    for role in ["admin", "employee", "catalog_only"] {
        assert!(permits(role, "catalog.edit"));
        for action in [
            "catalog.price",
            "inventory.adjust",
            "payments.settings",
            "staff.invite.admin",
            "domains.manage",
            "storefront.restore",
            "unknown",
        ] {
            assert!(!permits(role, action));
        }
    }
    assert!(permits("employee", "orders.fulfill"));
    for action in [
        "orders.fulfill",
        "orders.draft",
        "staff.list",
        "staff.change",
        "agents.manage",
    ] {
        assert!(!permits("catalog_only", action));
    }
    assert!(!permits("employee", "orders.draft"));
    assert!(!permits("employee", "staff.invite.employee"));
    assert!(permits("admin", "staff.invite.employee"));
    assert!(!permits("unknown", "catalog.edit"));
}
