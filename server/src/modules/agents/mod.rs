//! The people who distribute books: their records, their portal logins and
//! how they are doing (stock held, orders open and delivered, differences found).

use salvo::prelude::*;
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::FromRow;
use uuid::Uuid;

use crate::{
    audit, auth,
    auth::{end_all_sessions, Kind},
    error::{ApiError, Reply, Res},
    modules::{payments, stock},
    rules,
    state::app,
    util,
};

pub fn router() -> Router {
    Router::new()
        .get(list)
        .post(create)
        .push(Router::with_path("{id}").get(show).put(update).delete(remove))
        .push(Router::with_path("{id}/login").post(save_login))
        .push(Router::with_path("{id}/login/status").post(set_login_status))
        .push(Router::with_path("{id}/login/reset-password").post(reset_login_password))
}

#[derive(Serialize, FromRow)]
struct AgentRow {
    id: Uuid,
    fullname: String,
    phone: String,
    email: Option<String>,
    state: String,
    held: i64,
    pending: i64,
    delivered: i64,
    failed: i64,
    open_counts: i64,
    /// Money to turn in: delivered orders not yet paid for, less the agent's delivery pay.
    owed: i64,
    login_email: Option<String>,
    login_status: Option<String>,
    last_login_at: Option<chrono::DateTime<chrono::Utc>>,
    created_at: Option<chrono::DateTime<chrono::Utc>>,
}

const AGENT_SELECT: &str = "SELECT a.id, a.fullname, a.phone, a.email, a.state,
    coalesce((SELECT sum(qty) FROM stock.entry e WHERE e.agent_id = a.id AND e.voided_at IS NULL), 0)::bigint AS held,
    (SELECT count(*) FROM public.orders o WHERE o.agent_id = a.id AND o.archived_on IS NULL AND coalesce(o.delivery_status, 'pending') = 'pending') AS pending,
    (SELECT count(*) FROM public.orders o WHERE o.agent_id = a.id AND o.archived_on IS NULL AND o.delivery_status = 'delivered') AS delivered,
    (SELECT count(*) FROM public.orders o WHERE o.agent_id = a.id AND o.archived_on IS NULL AND o.delivery_status = 'failed') AS failed,
    (SELECT count(*) FROM stock.count c WHERE c.agent_id = a.id AND c.status = 'open') AS open_counts,
    coalesce((SELECT sum(greatest(o.order_amount - greatest(coalesce(o.delivery_cost, 0), 0), 0)) FROM public.orders o WHERE o.agent_id = a.id AND o.archived_on IS NULL AND o.delivery_status = 'delivered' AND o.payment_status <> 'paid'), 0)::bigint AS owed,
    l.email AS login_email, l.status AS login_status, l.last_login_at, a.created_at
    FROM public.agents a LEFT JOIN stock.agent_account l ON l.agent_id = a.id";

fn agent_id(req: &Request) -> Result<Uuid, ApiError> {
    req.param::<String>("id").and_then(|s| Uuid::parse_str(&s).ok()).ok_or_else(|| ApiError::bad("that isn't a valid agent id"))
}

#[handler]
async fn list(req: &mut Request, depot: &mut Depot) -> Res {
    let state = app(depot).clone();
    let q = req.query::<String>("q").unwrap_or_default();
    let st = req.query::<String>("state").unwrap_or_default();
    let digits: String = q.chars().filter(|c| c.is_ascii_digit()).collect();
    let rows: Vec<AgentRow> = sqlx::query_as(&format!(
        "{AGENT_SELECT} WHERE ($1 = '' OR a.fullname ILIKE '%' || $1 || '%' OR a.email ILIKE '%' || $1 || '%' OR ($2 <> '' AND a.phone LIKE '%' || $2 || '%')) AND ($3 = '' OR a.state = $3) ORDER BY lower(a.fullname)"
    ))
    .bind(q.trim())
    .bind(if digits.len() >= 3 { digits } else { String::new() })
    .bind(st.trim())
    .fetch_all(&state.db)
    .await?;
    Ok(Reply::ok(rows))
}

#[handler]
async fn show(req: &mut Request, depot: &mut Depot) -> Res {
    let state = app(depot).clone();
    let id = agent_id(req)?;
    let agent: AgentRow = sqlx::query_as(&format!("{AGENT_SELECT} WHERE a.id = $1")).bind(id).fetch_optional(&state.db).await?.ok_or_else(|| ApiError::not_found("that agent doesn't exist"))?;
    let holdings = stock::holdings(&state.db, id).await?;
    let entries: Vec<stock::EntryRow> = sqlx::query_as(&format!("{} WHERE e.agent_id = $1 ORDER BY e.created_at DESC LIMIT 50", stock::ENTRY_SELECT)).bind(id).fetch_all(&state.db).await?;
    let counts: Vec<stock::CountRow> = sqlx::query_as(&format!("{} WHERE c.agent_id = $1 ORDER BY c.created_at DESC LIMIT 20", stock::COUNT_SELECT)).bind(id).fetch_all(&state.db).await?;
    let earned: Option<i64> = sqlx::query_scalar("SELECT sum(delivery_cost)::bigint FROM public.orders WHERE agent_id = $1 AND delivery_status = 'delivered'").bind(id).fetch_one(&state.db).await?;
    let money = payments::agent_money(&state.db, id).await?;
    let payment_rows: Vec<payments::Remittance> = sqlx::query_as(&format!("{} WHERE r.agent_id = $1 AND r.status <> 'failed' ORDER BY r.created_at DESC LIMIT 20", payments::REMITTANCE_SELECT)).bind(id).fetch_all(&state.db).await?;
    Ok(Reply::ok(json!({ "agent": agent, "holdings": holdings, "entries": entries, "counts": counts, "delivery_pay": earned.unwrap_or(0), "money": money, "payments": payment_rows })))
}

#[derive(Deserialize)]
struct AgentBody {
    fullname: String,
    phone: String,
    email: Option<String>,
    state: String,
}

struct Clean {
    fullname: String,
    phone: String,
    email: Option<String>,
    state: &'static str,
}

fn clean(b: AgentBody) -> Result<Clean, ApiError> {
    let fullname = b.fullname.trim().to_string();
    if fullname.chars().count() < 3 || fullname.len() > 120 {
        return Err(ApiError::bad("enter the agent's full name"));
    }
    let phone = util::normalize_phone(&b.phone).ok_or_else(|| ApiError::bad("enter a valid phone number, like 0803 123 4567"))?;
    let email = b.email.map(|e| e.trim().to_lowercase()).filter(|e| !e.is_empty());
    if let Some(e) = &email {
        if !util::valid_email(e) {
            return Err(ApiError::bad("that email address doesn't look right"));
        }
    }
    let state = rules::canonical_state(&b.state).ok_or_else(|| ApiError::bad("choose a state from the list"))?;
    Ok(Clean { fullname, phone, email, state })
}

fn phone_taken(e: ApiError) -> ApiError {
    match e {
        ApiError::Conflict(_) => ApiError::conflict("another agent already has that phone number"),
        o => o,
    }
}

#[handler]
async fn create(req: &mut Request, depot: &mut Depot) -> Res {
    let state = app(depot).clone();
    let c = clean(req.parse_json().await?)?;
    let id: Uuid = sqlx::query_scalar("INSERT INTO public.agents (fullname, phone, email, state) VALUES ($1,$2,$3,$4) RETURNING id")
        .bind(&c.fullname)
        .bind(&c.phone)
        .bind(&c.email)
        .bind(c.state)
        .fetch_one(&state.db)
        .await
        .map_err(|e| phone_taken(e.into()))?;
    audit::log(&state.db, &auth::principal(depot)?.actor(), "create_agent", "agent", &id.to_string(), json!({ "name": c.fullname })).await;
    Ok(Reply::ok(json!({ "id": id })))
}

#[handler]
async fn update(req: &mut Request, depot: &mut Depot) -> Res {
    let state = app(depot).clone();
    let id = agent_id(req)?;
    let c = clean(req.parse_json().await?)?;
    let n = sqlx::query("UPDATE public.agents SET fullname = $2, phone = $3, email = $4, state = $5 WHERE id = $1")
        .bind(id)
        .bind(&c.fullname)
        .bind(&c.phone)
        .bind(&c.email)
        .bind(c.state)
        .execute(&state.db)
        .await
        .map_err(|e| phone_taken(e.into()))?
        .rows_affected();
    if n == 0 {
        return Err(ApiError::not_found("that agent doesn't exist"));
    }
    audit::log(&state.db, &auth::principal(depot)?.actor(), "update_agent", "agent", &id.to_string(), json!({ "name": c.fullname })).await;
    Ok(Reply::done())
}

/// An agent with orders or a stock history stays on record (disable their login instead).
#[handler]
async fn remove(req: &mut Request, depot: &mut Depot) -> Res {
    let state = app(depot).clone();
    let id = agent_id(req)?;
    let used: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM public.orders WHERE agent_id = $1) OR EXISTS (SELECT 1 FROM stock.entry WHERE agent_id = $1 AND kind <> 'opening') OR EXISTS (SELECT 1 FROM stock.count WHERE agent_id = $1)")
        .bind(id)
        .fetch_one(&state.db)
        .await?;
    if used {
        return Err(ApiError::bad("this agent has orders or a stock record, so they stay on file; disable their login instead"));
    }
    sqlx::query("DELETE FROM stock.entry WHERE agent_id = $1 AND kind = 'opening'").bind(id).execute(&state.db).await?;
    let n = sqlx::query("DELETE FROM public.agents WHERE id = $1").bind(id).execute(&state.db).await?.rows_affected();
    if n == 0 {
        return Err(ApiError::not_found("that agent doesn't exist"));
    }
    audit::log(&state.db, &auth::principal(depot)?.actor(), "delete_agent", "agent", &id.to_string(), json!({})).await;
    Ok(Reply::done())
}

// ── Portal login ────────────────────────────────────────────────────────────

#[derive(Deserialize)]
struct LoginBody {
    email: String,
    password: Option<String>,
}

/// Creates the agent's portal login, or changes its email. The password is
/// shown once, here, when the server made it.
#[handler]
async fn save_login(req: &mut Request, depot: &mut Depot) -> Res {
    let state = app(depot).clone();
    let id = agent_id(req)?;
    let b: LoginBody = req.parse_json().await?;
    let email = b.email.trim().to_lowercase();
    if !util::valid_email(&email) {
        return Err(ApiError::bad("enter a valid email address"));
    }
    let exists: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM public.agents WHERE id = $1)").bind(id).fetch_one(&state.db).await?;
    if !exists {
        return Err(ApiError::not_found("that agent doesn't exist"));
    }
    let has: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM stock.agent_account WHERE agent_id = $1)").bind(id).fetch_one(&state.db).await?;
    let mut shown: Option<String> = None;
    if has {
        sqlx::query("UPDATE stock.agent_account SET email = $2 WHERE agent_id = $1").bind(id).bind(&email).execute(&state.db).await.map_err(|e| match ApiError::from(e) {
            ApiError::Conflict(_) => ApiError::conflict("someone else already uses that email"),
            o => o,
        })?;
    } else {
        let password = b.password.filter(|p| !p.is_empty()).unwrap_or_else(|| util::random_password(10));
        util::check_password_rule(&password).map_err(ApiError::bad)?;
        sqlx::query("INSERT INTO stock.agent_account (agent_id, email, password_hash) VALUES ($1, $2, $3)")
            .bind(id)
            .bind(&email)
            .bind(util::hash_password(&password)?)
            .execute(&state.db)
            .await
            .map_err(|e| match ApiError::from(e) {
                ApiError::Conflict(_) => ApiError::conflict("someone else already uses that email"),
                o => o,
            })?;
        shown = Some(password);
    }
    audit::log(&state.db, &auth::principal(depot)?.actor(), if has { "update_agent_login" } else { "create_agent_login" }, "agent", &id.to_string(), json!({ "email": email })).await;
    Ok(Reply::ok(json!({ "email": email, "password": shown })))
}

#[derive(Deserialize)]
struct StatusBody {
    status: String,
}

#[handler]
async fn set_login_status(req: &mut Request, depot: &mut Depot) -> Res {
    let state = app(depot).clone();
    let id = agent_id(req)?;
    let b: StatusBody = req.parse_json().await?;
    if !matches!(b.status.as_str(), "active" | "disabled") {
        return Err(ApiError::bad("status is active or disabled"));
    }
    let n = sqlx::query("UPDATE stock.agent_account SET status = $2 WHERE agent_id = $1").bind(id).bind(&b.status).execute(&state.db).await?.rows_affected();
    if n == 0 {
        return Err(ApiError::not_found("this agent has no login yet"));
    }
    if b.status == "disabled" {
        end_all_sessions(&state.db, Kind::Agent, id).await;
    }
    audit::log(&state.db, &auth::principal(depot)?.actor(), "agent_login_status", "agent", &id.to_string(), json!({ "status": b.status })).await;
    Ok(Reply::done())
}

#[derive(Deserialize, Default)]
struct PwBody {
    password: Option<String>,
}

#[handler]
async fn reset_login_password(req: &mut Request, depot: &mut Depot) -> Res {
    let state = app(depot).clone();
    let id = agent_id(req)?;
    let b: PwBody = req.parse_json().await.unwrap_or_default();
    let password = b.password.filter(|p| !p.is_empty()).unwrap_or_else(|| util::random_password(10));
    util::check_password_rule(&password).map_err(ApiError::bad)?;
    let n = sqlx::query("UPDATE stock.agent_account SET password_hash = $2 WHERE agent_id = $1").bind(id).bind(util::hash_password(&password)?).execute(&state.db).await?.rows_affected();
    if n == 0 {
        return Err(ApiError::not_found("this agent has no login yet"));
    }
    end_all_sessions(&state.db, Kind::Agent, id).await;
    audit::log(&state.db, &auth::principal(depot)?.actor(), "reset_agent_password", "agent", &id.to_string(), json!({})).await;
    Ok(Reply::ok(json!({ "password": password })))
}
