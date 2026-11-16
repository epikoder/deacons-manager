//! Office users and their roles. Creating and editing users and roles needs
//! `team.write`; making someone an owner, touching an owner, and resetting
//! another person's password are owner-only; the last owner can't be removed
//! or demoted.

use salvo::prelude::*;
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::FromRow;
use uuid::Uuid;

use crate::{
    audit,
    auth::{self, end_all_sessions, handlers::set_password, Kind},
    error::{ApiError, Reply, Res},
    perms,
    state::app,
    util,
};

pub mod cli;

pub fn router() -> Router {
    Router::new()
        .push(Router::with_path("permissions").get(list_permissions))
        .push(Router::with_path("users").get(list_users).post(create_user))
        .push(Router::with_path("users/{id}").put(update_user).delete(remove_user))
        .push(Router::with_path("users/{id}/restore").post(restore_user))
        .push(Router::with_path("users/{id}/reset-password").post(reset_password))
        .push(Router::with_path("roles").get(list_roles).post(save_role))
        .push(Router::with_path("roles/{id}").put(save_role).delete(delete_role))
}

fn id_param(req: &Request, name: &str) -> Result<Uuid, ApiError> {
    req.param::<String>(name).and_then(|s| Uuid::parse_str(&s).ok()).ok_or_else(|| ApiError::bad("that isn't a valid id"))
}

#[handler]
async fn list_permissions() -> Res {
    let areas: Vec<_> = perms::AREAS.iter().map(|a| json!({ "key": a.key, "label": a.label, "description": a.description })).collect();
    Ok(Reply::ok(json!({ "areas": areas, "permissions": perms::catalogue() })))
}

// ── Users ───────────────────────────────────────────────────────────────────

#[derive(Serialize, FromRow)]
struct UserRow {
    id: Uuid,
    email: String,
    fname: Option<String>,
    lname: Option<String>,
    role_id: Option<Uuid>,
    role: Option<String>,
    role_label: Option<String>,
    created_at: chrono::DateTime<chrono::Utc>,
    deleted_at: Option<chrono::DateTime<chrono::Utc>>,
}

const USER_SELECT: &str = "SELECT u.id, u.email, u.user_raw_meta_data->>'fname' AS fname, u.user_raw_meta_data->>'lname' AS lname,
    r.id AS role_id, r.name AS role, r.label AS role_label, u.created_at AT TIME ZONE 'UTC' AS created_at, u.deleted_at AT TIME ZONE 'UTC' AS deleted_at
    FROM auth.users u LEFT JOIN rbac.member m ON m.user_id = u.id LEFT JOIN rbac.role r ON r.id = m.role_id";

#[handler]
async fn list_users(depot: &mut Depot) -> Res {
    let state = app(depot).clone();
    let rows: Vec<UserRow> = sqlx::query_as(&format!("{USER_SELECT} ORDER BY u.deleted_at NULLS FIRST, lower(u.email)")).fetch_all(&state.db).await?;
    Ok(Reply::ok(rows))
}

#[derive(Deserialize)]
struct UserBody {
    email: String,
    fname: Option<String>,
    lname: Option<String>,
    role_id: Uuid,
    password: Option<String>,
}

#[derive(FromRow)]
struct RoleRef {
    name: String,
}

/// Making someone an owner (or changing an owner) is for owners.
async fn guard_owner_change(state: &crate::state::AppState, depot: &Depot, target_role: Uuid, current_target: Option<Uuid>) -> Result<(), ApiError> {
    let actor = auth::office(depot)?;
    if perms::is_owner(&actor.permissions) {
        return Ok(());
    }
    let wants: RoleRef = sqlx::query_as("SELECT name FROM rbac.role WHERE id = $1").bind(target_role).fetch_one(&state.db).await.map_err(|_| ApiError::bad("choose a role"))?;
    if wants.name == "owner" {
        return Err(ApiError::forbidden("only an owner can make someone an owner"));
    }
    if let Some(u) = current_target {
        let is_owner: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM rbac.member m JOIN rbac.role r ON r.id = m.role_id WHERE m.user_id = $1 AND r.name = 'owner')")
            .bind(u)
            .fetch_one(&state.db)
            .await?;
        if is_owner {
            return Err(ApiError::forbidden("only an owner can change an owner"));
        }
    }
    Ok(())
}

async fn owners_left(state: &crate::state::AppState, excluding: Uuid) -> Result<i64, ApiError> {
    Ok(sqlx::query_scalar(
        "SELECT count(*) FROM rbac.member m JOIN rbac.role r ON r.id = m.role_id JOIN auth.users u ON u.id = m.user_id WHERE r.name = 'owner' AND u.deleted_at IS NULL AND u.id <> $1",
    )
    .bind(excluding)
    .fetch_one(&state.db)
    .await?)
}

/// What the legacy `auth.users.role` column should say for a role.
fn legacy_role(name: &str) -> &'static str {
    if name == "owner" {
        "admin"
    } else {
        "authenticated"
    }
}

#[handler]
async fn create_user(req: &mut Request, depot: &mut Depot) -> Res {
    let state = app(depot).clone();
    let b: UserBody = req.parse_json().await?;
    let email = b.email.trim().to_lowercase();
    if !util::valid_email(&email) {
        return Err(ApiError::bad("enter a valid email address"));
    }
    guard_owner_change(&state, depot, b.role_id, None).await?;
    let password = b.password.filter(|p| !p.is_empty()).unwrap_or_else(|| util::random_password(12));
    util::check_password_rule(&password).map_err(ApiError::bad)?;
    let hash = util::hash_password(&password)?;
    let role: RoleRef = sqlx::query_as("SELECT name FROM rbac.role WHERE id = $1").bind(b.role_id).fetch_one(&state.db).await.map_err(|_| ApiError::bad("choose a role"))?;
    let taken: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM auth.users WHERE lower(email) = $1 AND deleted_at IS NULL)").bind(&email).fetch_one(&state.db).await?;
    if taken {
        return Err(ApiError::conflict("a user with that email already exists"));
    }
    let mut tx = state.db.begin().await?;
    let id: Uuid = sqlx::query_scalar("INSERT INTO auth.users (email, password, role, user_raw_meta_data) VALUES ($1, $2, $3, jsonb_build_object('fname', $4::text, 'lname', $5::text)) RETURNING id")
        .bind(&email)
        .bind(&hash)
        .bind(legacy_role(&role.name))
        .bind(b.fname.unwrap_or_default().trim())
        .bind(b.lname.unwrap_or_default().trim())
        .fetch_one(&mut *tx)
        .await?;
    let actor = auth::office(depot)?;
    sqlx::query("INSERT INTO rbac.member (user_id, role_id, assigned_by) VALUES ($1, $2, $3)").bind(id).bind(b.role_id).bind(&actor.email).execute(&mut *tx).await?;
    tx.commit().await?;
    audit::log(&state.db, &auth::principal(depot)?.actor(), "create_user", "user", &id.to_string(), json!({ "email": email, "role": role.name })).await;
    // The password is shown once, here.
    Ok(Reply::ok(json!({ "id": id, "email": email, "role": role.name, "password": password })))
}

#[handler]
async fn update_user(req: &mut Request, depot: &mut Depot) -> Res {
    let state = app(depot).clone();
    let id = id_param(req, "id")?;
    let b: UserBody = req.parse_json().await?;
    let email = b.email.trim().to_lowercase();
    if !util::valid_email(&email) {
        return Err(ApiError::bad("enter a valid email address"));
    }
    guard_owner_change(&state, depot, b.role_id, Some(id)).await?;
    let role: RoleRef = sqlx::query_as("SELECT name FROM rbac.role WHERE id = $1").bind(b.role_id).fetch_one(&state.db).await.map_err(|_| ApiError::bad("choose a role"))?;
    let was_owner: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM rbac.member m JOIN rbac.role r ON r.id = m.role_id WHERE m.user_id = $1 AND r.name = 'owner')").bind(id).fetch_one(&state.db).await?;
    if was_owner && role.name != "owner" && owners_left(&state, id).await? == 0 {
        return Err(ApiError::bad("this is the last owner; make someone else an owner first"));
    }
    let taken: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM auth.users WHERE lower(email) = $1 AND deleted_at IS NULL AND id <> $2)").bind(&email).bind(id).fetch_one(&state.db).await?;
    if taken {
        return Err(ApiError::conflict("a user with that email already exists"));
    }
    let mut tx = state.db.begin().await?;
    let n = sqlx::query("UPDATE auth.users SET email = $2, role = $3, user_raw_meta_data = coalesce(user_raw_meta_data, '{}'::jsonb) || jsonb_build_object('fname', $4::text, 'lname', $5::text) WHERE id = $1 AND deleted_at IS NULL")
        .bind(id)
        .bind(&email)
        .bind(legacy_role(&role.name))
        .bind(b.fname.unwrap_or_default().trim())
        .bind(b.lname.unwrap_or_default().trim())
        .execute(&mut *tx)
        .await?
        .rows_affected();
    if n == 0 {
        return Err(ApiError::not_found("that user doesn't exist"));
    }
    let actor = auth::office(depot)?;
    sqlx::query("INSERT INTO rbac.member (user_id, role_id, assigned_by) VALUES ($1, $2, $3) ON CONFLICT (user_id) DO UPDATE SET role_id = EXCLUDED.role_id, assigned_by = EXCLUDED.assigned_by, assigned_at = now()")
        .bind(id)
        .bind(b.role_id)
        .bind(&actor.email)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    // A role or address change takes effect now, not at the next sign-in.
    end_all_sessions(&state.db, Kind::Office, id).await;
    audit::log(&state.db, &auth::principal(depot)?.actor(), "update_user", "user", &id.to_string(), json!({ "email": email, "role": role.name })).await;
    Ok(Reply::done())
}

#[handler]
async fn remove_user(req: &mut Request, depot: &mut Depot) -> Res {
    let state = app(depot).clone();
    let id = id_param(req, "id")?;
    let actor = auth::office(depot)?.clone();
    if actor.id == id {
        return Err(ApiError::bad("you can't remove yourself"));
    }
    guard_owner_change(&state, depot, Uuid::nil(), Some(id)).await.or_else(|e| if let ApiError::BadRequest(_) = e { Ok(()) } else { Err(e) })?;
    let was_owner: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM rbac.member m JOIN rbac.role r ON r.id = m.role_id WHERE m.user_id = $1 AND r.name = 'owner')").bind(id).fetch_one(&state.db).await?;
    if was_owner && owners_left(&state, id).await? == 0 {
        return Err(ApiError::bad("this is the last owner; make someone else an owner first"));
    }
    let n = sqlx::query("UPDATE auth.users SET deleted_at = now() WHERE id = $1 AND deleted_at IS NULL").bind(id).execute(&state.db).await?.rows_affected();
    if n == 0 {
        return Err(ApiError::not_found("that user doesn't exist"));
    }
    end_all_sessions(&state.db, Kind::Office, id).await;
    audit::log(&state.db, &actor_of(depot)?, "remove_user", "user", &id.to_string(), json!({})).await;
    Ok(Reply::done())
}

fn actor_of(depot: &Depot) -> Result<audit::Actor, ApiError> {
    Ok(auth::principal(depot)?.actor())
}

#[handler]
async fn restore_user(req: &mut Request, depot: &mut Depot) -> Res {
    let state = app(depot).clone();
    let id = id_param(req, "id")?;
    let taken: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM auth.users a JOIN auth.users b ON lower(a.email) = lower(b.email) AND b.id <> a.id AND b.deleted_at IS NULL WHERE a.id = $1)").bind(id).fetch_one(&state.db).await?;
    if taken {
        return Err(ApiError::conflict("someone else now uses that email"));
    }
    let n = sqlx::query("UPDATE auth.users SET deleted_at = NULL WHERE id = $1 AND deleted_at IS NOT NULL").bind(id).execute(&state.db).await?.rows_affected();
    if n == 0 {
        return Err(ApiError::not_found("that user isn't removed"));
    }
    audit::log(&state.db, &actor_of(depot)?, "restore_user", "user", &id.to_string(), json!({})).await;
    Ok(Reply::done())
}

#[derive(Deserialize, Default)]
struct PasswordBody {
    password: Option<String>,
}

/// Owners only: sets a new password for someone else and ends their sessions.
#[handler]
async fn reset_password(req: &mut Request, depot: &mut Depot) -> Res {
    let state = app(depot).clone();
    let actor = auth::require_owner(depot)?.clone();
    let id = id_param(req, "id")?;
    let b: PasswordBody = req.parse_json().await.unwrap_or_default();
    let password = b.password.filter(|p| !p.is_empty()).unwrap_or_else(|| util::random_password(12));
    util::check_password_rule(&password).map_err(ApiError::bad)?;
    set_password(&state.db, Kind::Office, id, &util::hash_password(&password)?).await?;
    end_all_sessions(&state.db, Kind::Office, id).await;
    audit::log(&state.db, &auth::principal(depot)?.actor(), "reset_password", "user", &id.to_string(), json!({ "by": actor.email })).await;
    Ok(Reply::ok(json!({ "password": password })))
}

// ── Roles ───────────────────────────────────────────────────────────────────

#[derive(Serialize, FromRow)]
struct RoleOut {
    id: Uuid,
    name: String,
    label: String,
    description: String,
    permissions: Vec<String>,
    is_system: bool,
    members: i64,
}

#[handler]
async fn list_roles(depot: &mut Depot) -> Res {
    let state = app(depot).clone();
    let rows: Vec<RoleOut> = sqlx::query_as(
        "SELECT r.id, r.name, r.label, r.description, r.permissions, r.is_system,
                (SELECT count(*) FROM rbac.member m JOIN auth.users u ON u.id = m.user_id WHERE m.role_id = r.id AND u.deleted_at IS NULL) AS members
         FROM rbac.role r ORDER BY r.is_system DESC, r.name",
    )
    .fetch_all(&state.db)
    .await?;
    Ok(Reply::ok(rows))
}

#[derive(Deserialize)]
struct RoleBody {
    name: Option<String>,
    label: String,
    description: Option<String>,
    permissions: Vec<String>,
}

#[handler]
async fn save_role(req: &mut Request, depot: &mut Depot) -> Res {
    let state = app(depot).clone();
    let id = req.param::<String>("id").and_then(|s| Uuid::parse_str(&s).ok());
    let b: RoleBody = req.parse_json().await?;
    let label = b.label.trim().to_string();
    if label.is_empty() || label.len() > 60 {
        return Err(ApiError::bad("give the role a name (60 characters at most)"));
    }
    let permissions = perms::normalise(b.permissions).map_err(ApiError::bad)?;
    // Only an owner may hand out the whole of `*` or team control.
    let actor = auth::office(depot)?;
    if !perms::is_owner(&actor.permissions) && (permissions.iter().any(|p| p == "*") || permissions.iter().any(|p| p.starts_with("team."))) {
        return Err(ApiError::forbidden("only an owner can grant everything or control of the team"));
    }
    let description = b.description.unwrap_or_default();
    let role: RoleOut = match id {
        Some(id) => {
            let sys: Option<bool> = sqlx::query_scalar("SELECT is_system FROM rbac.role WHERE id = $1").bind(id).fetch_optional(&state.db).await?;
            match sys {
                None => return Err(ApiError::not_found("that role doesn't exist")),
                Some(true) => return Err(ApiError::bad("the built-in roles can't be edited; make a new role instead")),
                Some(false) => {}
            }
            sqlx::query_as("UPDATE rbac.role SET label = $2, description = $3, permissions = $4, updated_at = now() WHERE id = $1 RETURNING id, name, label, description, permissions, is_system, 0::bigint AS members")
                .bind(id)
                .bind(&label)
                .bind(&description)
                .bind(&permissions)
                .fetch_one(&state.db)
                .await?
        }
        None => {
            let name = b.name.unwrap_or_default().trim().to_lowercase();
            if !regex::Regex::new(r"^[a-z][a-z0-9_-]{1,39}$").unwrap().is_match(&name) {
                return Err(ApiError::bad("the short name is lowercase letters, digits, - or _, starting with a letter"));
            }
            sqlx::query_as("INSERT INTO rbac.role (name, label, description, permissions) VALUES ($1, $2, $3, $4) RETURNING id, name, label, description, permissions, is_system, 0::bigint AS members")
                .bind(&name)
                .bind(&label)
                .bind(&description)
                .bind(&permissions)
                .fetch_one(&state.db)
                .await
                .map_err(|e| match ApiError::from(e) {
                    ApiError::Conflict(_) => ApiError::conflict("another role already uses that short name"),
                    other => other,
                })?
        }
    };
    // People already in the role pick up the change at once.
    sqlx::query("UPDATE server.session SET revoked_at = now() WHERE kind = 'office' AND revoked_at IS NULL AND principal_id IN (SELECT user_id FROM rbac.member WHERE role_id = $1)")
        .bind(role.id)
        .execute(&state.db)
        .await?;
    audit::log(&state.db, &actor_of(depot)?, if id.is_some() { "update_role" } else { "create_role" }, "role", &role.id.to_string(), json!({ "name": role.name, "permissions": role.permissions })).await;
    Ok(Reply::ok(role))
}

#[handler]
async fn delete_role(req: &mut Request, depot: &mut Depot) -> Res {
    let state = app(depot).clone();
    let id = id_param(req, "id")?;
    let row: Option<(bool, i64)> = sqlx::query_as("SELECT is_system, (SELECT count(*) FROM rbac.member WHERE role_id = $1) FROM rbac.role WHERE id = $1").bind(id).fetch_optional(&state.db).await?;
    let Some((system, members)) = row else {
        return Err(ApiError::not_found("that role doesn't exist"));
    };
    if system {
        return Err(ApiError::bad("the built-in roles can't be deleted"));
    }
    if members > 0 {
        return Err(ApiError::bad("people still have this role; give them another first"));
    }
    sqlx::query("DELETE FROM rbac.role WHERE id = $1").bind(id).execute(&state.db).await?;
    audit::log(&state.db, &actor_of(depot)?, "delete_role", "role", &id.to_string(), json!({})).await;
    Ok(Reply::done())
}
