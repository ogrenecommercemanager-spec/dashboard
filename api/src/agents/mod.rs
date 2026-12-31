mod repository;
mod service;
use crate::{
    error::{rejection, RequestId},
    state::AppState,
    tenancy::Context,
};
use axum::{
    extract::{rejection::JsonRejection, Path, State},
    http::{HeaderMap, StatusCode as S},
    response::{IntoResponse, Response},
    Extension, Json,
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use service::Failure;
use uuid::Uuid;

fn fail(request: Uuid, error: Failure) -> Response {
    match error {
        Failure::Invalid => rejection(S::BAD_REQUEST, "INVALID_INPUT"),
        Failure::Denied => rejection(S::FORBIDDEN, "FORBIDDEN"),
        Failure::Missing => rejection(S::NOT_FOUND, "NOT_FOUND"),
        Failure::Stale => rejection(S::CONFLICT, "REVIEW_CHANGED"),
        Failure::Paused => rejection(S::CONFLICT, "AGENTS_PAUSED"),
        Failure::Limit => rejection(S::TOO_MANY_REQUESTS, "GRANT_EXHAUSTED"),
        Failure::Database(sqlstate) => {
            tracing::error!(request_id=%request,?sqlstate,"agent transaction failed");
            rejection(S::INTERNAL_SERVER_ERROR, "DB_ERROR")
        }
    }
}
fn reply(status: S, body: impl Serialize) -> Response {
    (status, [("cache-control", "no-store")], Json(body)).into_response()
}
pub async fn state(State(s): State<AppState>, ctx: Context) -> Response {
    match service::state(&s.pool, &ctx).await {
        Ok(data) => reply(S::OK, data),
        Err(e) => fail(ctx.request_id, e),
    }
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GrantRequest {
    product_id: Uuid,
}
pub async fn grant(
    State(s): State<AppState>,
    ctx: Context,
    body: Result<Json<GrantRequest>, JsonRejection>,
) -> Response {
    let Ok(Json(input)) = body else {
        return fail(ctx.request_id, Failure::Invalid);
    };
    match service::grant(&s.pool, &ctx, input.product_id).await {
        Ok((id, token)) => reply(S::CREATED, json!({"id":id,"token":token})),
        Err(e) => fail(ctx.request_id, e),
    }
}
pub async fn revoke(State(s): State<AppState>, ctx: Context, Path(id): Path<String>) -> Response {
    let Ok(id) = id.parse() else {
        return fail(ctx.request_id, Failure::Invalid);
    };
    match service::revoke(&s.pool, &ctx, id).await {
        Ok(()) => reply(S::OK, json!({"id":id})),
        Err(e) => fail(ctx.request_id, e),
    }
}
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Mode {
    mode: String,
}
pub async fn mode(
    State(s): State<AppState>,
    ctx: Context,
    body: Result<Json<Mode>, JsonRejection>,
) -> Response {
    let Ok(Json(input)) = body else {
        return fail(ctx.request_id, Failure::Invalid);
    };
    match service::mode(&s.pool, &ctx, &input.mode).await {
        Ok(()) => reply(S::OK, input),
        Err(e) => fail(ctx.request_id, e),
    }
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Draft {
    product_id: Uuid,
    description: String,
}
// Separate credential type. No fallback to Firebase or fixture identities.
pub async fn draft(
    State(s): State<AppState>,
    Extension(RequestId(request)): Extension<RequestId>,
    headers: HeaderMap,
    body: Result<Json<Draft>, JsonRejection>,
) -> Response {
    let mut auth = headers.get_all("authorization").iter();
    let Some(token) = auth
        .next()
        .and_then(|h| h.to_str().ok()?.strip_prefix("Bearer "))
        .filter(|t| {
            auth.next().is_none()
                && t.strip_prefix("agt_")
                    .is_some_and(|v| v.len() == 64 && v.bytes().all(|b| b.is_ascii_hexdigit()))
        })
    else {
        return rejection(S::UNAUTHORIZED, "UNAUTHORIZED");
    };
    let mut scopes = headers.get_all("x-business-id").iter();
    let Some(business) = scopes
        .next()
        .and_then(|h| h.to_str().ok()?.parse().ok())
        .filter(|_| scopes.next().is_none())
    else {
        return fail(request, Failure::Invalid);
    };
    let Ok(Json(input)) = body else {
        return fail(request, Failure::Invalid);
    };
    match service::draft(
        &s.pool,
        business,
        request,
        token,
        input.product_id,
        &input.description,
    )
    .await
    {
        Ok(id) => reply(S::CREATED, json!({"id":id})),
        Err(e) => fail(request, e),
    }
}

pub async fn reviews(State(s): State<AppState>, ctx: Context) -> Response {
    match service::reviews(&s.pool, &ctx).await {
        Ok(rows) => reply(S::OK, rows),
        Err(e) => fail(ctx.request_id, e),
    }
}

pub async fn decide(
    State(s): State<AppState>,
    ctx: Context,
    body: Result<Json<service::Decision>, JsonRejection>,
) -> Response {
    let Ok(Json(input)) = body else {
        return fail(ctx.request_id, Failure::Invalid);
    };
    match service::decide(&s.pool, &ctx, input).await {
        Ok(row) => reply(S::OK, row),
        Err(e) => fail(ctx.request_id, e),
    }
}
