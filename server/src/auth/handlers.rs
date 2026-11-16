//! Sign in (office, agent, affiliate), refresh, sign out, who am I, change my password.

use std::time::Duration;

use salvo::prelude::*;
use serde::Deserialize;
use serde_json::json;
use uuid::Uuid;

use super::{end_session, principal, refresh, start_session, Kind, Principal};
use crate::{
    audit,
    error::{ApiError, Reply, Res},
    state::app,
    util,
};

#[derive(Deserialize)]
struct LoginBody {
    email: String,
    password: String,
    /// "office" (default), "agent" or "affiliate".
    portal: Option<String>,
}


const WRONG: &str = "invalid email or password";

#[handler]
pub async fn login(req: &mut Request, depot: &mut Depot) -> Res {
    let state = app(depot).clone();
    let body: LoginBody = req.parse_json().await.map_err(|_| ApiError::bad("enter your email and password"))?;
    let email = body.email.trim().to_lowercase();
    let kind = match body.portal.as_deref().unwrap_or("office") {
        "office" => Kind::Office,
        "agent" => Kind::Agent,
        "affiliate" => Kind::Affiliate,
        _ => return Err(ApiError::bad("unknown portal")),
    };
    // A few tries per address and per client, so a password can't be guessed.
    if !state.allow(&format!("login:e:{email}"), 10, Duration::from_secs(900)) || !state.allow(&format!("login:i:{}", util::client_ip(req)), 40, Duration::from_secs(900)) {
        return Err(ApiError::TooMany("too many attempts, try again in a few minutes".into()));
    }
    let ua = req.headers().get("user-agent").and_then(|v| v.to_str().ok()).unwrap_or("").to_string();

    let (id, hash, disabled): (Uuid, String, bool) = match kind {
        Kind::Office => {
            let r: Option<(Uuid, String)> = sqlx::query_as("SELECT id, password FROM auth.users WHERE lower(email) = $1 AND deleted_at IS NULL").bind(&email).fetch_optional(&state.db).await?;
            let (id, hash) = r.ok_or_else(|| ApiError::unauthorized(WRONG))?;
            (id, hash, false)
        }
        Kind::Agent => {
            let r: Option<(Uuid, String, String)> = sqlx::query_as("SELECT agent_id, password_hash, status FROM stock.agent_account WHERE lower(email) = $1").bind(&email).fetch_optional(&state.db).await?;
            let (id, hash, status) = r.ok_or_else(|| ApiError::unauthorized(WRONG))?;
            (id, hash, status != "active")
        }
        Kind::Affiliate => {
            let r: Option<(Uuid, String, String)> = sqlx::query_as("SELECT id, password_hash, status FROM affiliates.account WHERE lower(email) = $1").bind(&email).fetch_optional(&state.db).await?;
            let (id, hash, status) = r.ok_or_else(|| ApiError::unauthorized(WRONG))?;
            (id, hash, status != "active")
        }
    };
    if !util::check_password(&body.password, &hash) {
        return Err(ApiError::unauthorized(WRONG));
    }
    if disabled {
        return Err(ApiError::forbidden("this account has been disabled"));
    }
    // Loads the principal first, so an account without a role is refused before a session exists.
    let who = super::load_principal(&state.db, kind, id, Uuid::nil()).await?;
    let tokens = start_session(&state, kind, id, &ua).await?;
    match kind {
        Kind::Agent => {
            sqlx::query("UPDATE stock.agent_account SET last_login_at = now() WHERE agent_id = $1").bind(id).execute(&state.db).await?;
        }
        Kind::Affiliate => {
            sqlx::query("UPDATE affiliates.account SET last_login_at = now() WHERE id = $1").bind(id).execute(&state.db).await?;
        }
        Kind::Office => {}
    }
    audit::log(&state.db, &who.actor(), "login", kind.as_str(), &id.to_string(), json!({})).await;
    Ok(Reply::ok(json!({ "kind": kind.as_str(), "tokens": tokens, "user": who_json(&who) })))
}

pub fn who_json(p: &Principal) -> serde_json::Value {
    match p {
        Principal::Office(o) => json!({ "kind": "office", "id": o.id, "email": o.email, "name": o.name, "role": o.role, "role_label": o.role_label, "permissions": o.permissions }),
        Principal::Agent(a) => json!({ "kind": "agent", "id": a.agent_id, "email": a.email, "name": a.name, "state": a.state }),
        Principal::Affiliate(a) => json!({ "kind": "affiliate", "id": a.account_id, "affiliate_id": a.affiliate_id, "email": a.email, "name": a.name, "affiliate_name": a.affiliate_name, "sources": a.sources }),
    }
}

#[derive(Deserialize)]
struct RefreshBody {
    refresh: String,
}

#[handler]
pub async fn refresh_token(req: &mut Request, depot: &mut Depot) -> Res {
    let state = app(depot).clone();
    let body: RefreshBody = req.parse_json().await.map_err(|_| ApiError::unauthorized("your session has ended, sign in again"))?;
    let (kind, id, tokens) = refresh(&state, &body.refresh).await?;
    Ok(Reply::ok(json!({ "kind": kind.as_str(), "id": id, "tokens": tokens })))
}

#[handler]
pub async fn logout(depot: &mut Depot) -> Res {
    let state = app(depot).clone();
    let p = principal(depot)?;
    end_session(&state.db, p.session()).await;
    Ok(Reply::done())
}

/// Who is signed in, with what they may do.
#[handler]
pub async fn me(depot: &mut Depot) -> Res {
    Ok(Reply::ok(who_json(principal(depot)?)))
}

#[derive(Deserialize)]
struct ChangeBody {
    current_password: String,
    new_password: String,
}

#[handler]
pub async fn change_password(req: &mut Request, depot: &mut Depot) -> Res {
    let state = app(depot).clone();
    let b: ChangeBody = req.parse_json().await.map_err(|_| ApiError::bad("enter your current and new password"))?;
    util::check_password_rule(&b.new_password).map_err(ApiError::bad)?;
    let p = principal(depot)?.clone();
    let (current_hash, id): (String, Uuid) = match &p {
        Principal::Office(o) => (sqlx::query_scalar("SELECT password FROM auth.users WHERE id = $1").bind(o.id).fetch_one(&state.db).await?, o.id),
        Principal::Agent(a) => (sqlx::query_scalar("SELECT password_hash FROM stock.agent_account WHERE agent_id = $1").bind(a.agent_id).fetch_one(&state.db).await?, a.agent_id),
        Principal::Affiliate(a) => (sqlx::query_scalar("SELECT password_hash FROM affiliates.account WHERE id = $1").bind(a.account_id).fetch_one(&state.db).await?, a.account_id),
    };
    if !util::check_password(&b.current_password, &current_hash) {
        return Err(ApiError::bad("your current password isn't right"));
    }
    let hash = util::hash_password(&b.new_password)?;
    set_password(&state.db, p.kind(), id, &hash).await?;
    // Other devices are signed out; this one stays.
    sqlx::query("UPDATE server.session SET revoked_at = now() WHERE kind = $1 AND principal_id = $2 AND id <> $3 AND revoked_at IS NULL")
        .bind(p.kind().as_str())
        .bind(id)
        .bind(p.session())
        .execute(&state.db)
        .await?;
    audit::log(&state.db, &p.actor(), "change_password", p.kind().as_str(), &id.to_string(), json!({})).await;
    Ok(Reply::done())
}

/// Writes an already-hashed password for a person of `kind`. The caller
/// decides which of their sessions to end.
pub async fn set_password(db: &sqlx::PgPool, kind: Kind, id: Uuid, hash: &str) -> Result<(), ApiError> {
    let n = match kind {
        Kind::Office => sqlx::query("UPDATE auth.users SET password = $2, updated_at = now() WHERE id = $1 AND deleted_at IS NULL").bind(id).bind(hash).execute(db).await?.rows_affected(),
        Kind::Agent => sqlx::query("UPDATE stock.agent_account SET password_hash = $2 WHERE agent_id = $1").bind(id).bind(hash).execute(db).await?.rows_affected(),
        Kind::Affiliate => sqlx::query("UPDATE affiliates.account SET password_hash = $2 WHERE id = $1").bind(id).bind(hash).execute(db).await?.rows_affected(),
    };
    if n == 0 {
        return Err(ApiError::not_found("that login doesn't exist"));
    }
    Ok(())
}
