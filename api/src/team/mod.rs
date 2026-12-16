mod repository;
mod service;
use crate::{
    error::rejection,
    state::AppState,
    tenancy::{Context, Identity},
};
use axum::{
    extract::{rejection::JsonRejection, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    Json,
};
use service::Failure;
use uuid::Uuid;

fn fail(id: Uuid, f: Failure) -> Response {
    match f {
        Failure::Primary => rejection(StatusCode::CONFLICT, "TRANSFER_REQUIRED"),
        Failure::Missing => rejection(StatusCode::NOT_FOUND, "NOT_FOUND"),
        Failure::SelfInvite => rejection(StatusCode::BAD_REQUEST, "SELF_INVITATION"),
        Failure::Closed => rejection(StatusCode::FORBIDDEN, "ACCOUNT_CLOSED"),
        Failure::Invalid => rejection(StatusCode::BAD_REQUEST, "INVALID_INPUT"),
        Failure::Denied => rejection(StatusCode::FORBIDDEN, "FORBIDDEN"),
        Failure::AlreadyMember => rejection(StatusCode::CONFLICT, "ALREADY_MEMBER"),
        Failure::Database(sqlstate) => {
            tracing::error!(request_id=%id,?sqlstate,"team transaction failed");
            rejection(StatusCode::INTERNAL_SERVER_ERROR, "DB_ERROR")
        }
    }
}
pub async fn list(State(s): State<AppState>, ctx: Context) -> Response {
    match service::list(&s.pool, &ctx).await {
        Ok(rows) => Json(rows).into_response(),
        Err(e) => fail(ctx.request_id, e),
    }
}
pub async fn invite(
    State(s): State<AppState>,
    ctx: Context,
    body: Result<Json<service::Input>, JsonRejection>,
) -> Response {
    let Ok(Json(input)) = body else {
        return fail(ctx.request_id, Failure::Invalid);
    };
    match service::invite(&s.pool, &ctx, input).await {
        Ok(code) => (
            StatusCode::CREATED,
            [("cache-control", "no-store")],
            Json(serde_json::json!({"code":code})),
        )
            .into_response(),
        Err(e) => fail(ctx.request_id, e),
    }
}
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Code {
    code: Uuid,
}
pub async fn accept(
    State(s): State<AppState>,
    identity: Identity,
    body: Result<Json<Code>, JsonRejection>,
) -> Response {
    let Ok(Json(input)) = body else {
        return fail(identity.request_id, Failure::Invalid);
    };
    match service::accept(&s.pool, &identity, input.code).await {
        Ok(id) => (
            StatusCode::CREATED,
            Json(serde_json::json!({"business_id":id})),
        )
            .into_response(),
        Err(e) => fail(identity.request_id, e),
    }
}
pub async fn members(State(s): State<AppState>, ctx: Context) -> Response {
    match service::members(&s.pool, &ctx).await {
        Ok(rows) => Json(rows).into_response(),
        Err(e) => fail(ctx.request_id, e),
    }
}
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Change {
    role: String,
}
pub async fn change(
    State(s): State<AppState>,
    ctx: Context,
    axum::extract::Path(id): axum::extract::Path<String>,
    body: Result<Json<Change>, JsonRejection>,
) -> Response {
    let Ok(Json(input)) = body else {
        return fail(ctx.request_id, Failure::Invalid);
    };
    manage(s, ctx, id, Some(input.role)).await
}
pub async fn remove(
    State(s): State<AppState>,
    ctx: Context,
    axum::extract::Path(id): axum::extract::Path<String>,
) -> Response {
    manage(s, ctx, id, None).await
}
async fn manage(s: AppState, ctx: Context, id: String, role: Option<String>) -> Response {
    let Ok(id) = id.parse() else {
        return fail(ctx.request_id, Failure::Invalid);
    };
    match service::change(&s.pool, &ctx, id, role).await {
        Ok(row) => Json(row).into_response(),
        Err(e) => fail(ctx.request_id, e),
    }
}

pub async fn owners(State(s): State<AppState>, ctx: Context) -> Response {
    match service::owners(&s.pool, &ctx).await {
        Ok(rows) => Json(rows).into_response(),
        Err(e) => fail(ctx.request_id, e),
    }
}
pub async fn appoint(
    State(s): State<AppState>,
    ctx: Context,
    body: Result<Json<service::Appointment>, JsonRejection>,
) -> Response {
    let Ok(Json(input)) = body else {
        return fail(ctx.request_id, Failure::Invalid);
    };
    match service::appoint(&s.pool, &ctx, input).await {
        Ok(()) => Json(serde_json::json!({"id":ctx.request_id})).into_response(),
        Err(e) => fail(ctx.request_id, e),
    }
}
pub async fn close(State(s): State<AppState>, identity: Identity) -> Response {
    match service::close(&s.pool, &identity).await {
        Ok(()) => Json(serde_json::json!({"id":identity.request_id})).into_response(),
        Err(e) => fail(identity.request_id, e),
    }
}
