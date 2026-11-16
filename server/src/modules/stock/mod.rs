//! What each agent holds. Every movement of books is a line in an append-only
//! ledger; nothing is edited or deleted (a mistake is voided, with a reason).
//! An agent's stocktake is checked against the ledger and any difference is a
//! variance the office reviews.

use std::collections::BTreeMap;

use salvo::prelude::*;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sqlx::{FromRow, PgConnection, PgPool};
use uuid::Uuid;

use crate::{
    audit::{self, Actor},
    auth,
    error::{ApiError, Reply, Res},
    rules::SUBJECTS,
    state::app,
    util::paging,
};

pub fn router() -> Router {
    Router::new()
        .push(Router::with_path("summary").get(summary))
        .push(Router::with_path("subjects").get(subject_list))
        .push(Router::with_path("entries").get(list_entries).post(create_entry))
        .push(Router::with_path("entries/{id}/void").post(void_entry))
        .push(Router::with_path("counts").get(list_counts))
        .push(Router::with_path("counts/{id}/review").post(review_count))
}

// ── Ledger (shared with orders and the agent portal) ────────────────────────

pub struct NewEntry<'a> {
    pub agent_id: Uuid,
    pub kind: &'a str,
    pub subject: &'a str,
    pub qty: i32,
    pub order_id: Option<Uuid>,
    pub amount: Option<i32>,
    pub party: &'a str,
    pub note: &'a str,
    pub actor: &'a Actor,
}

/// Writes one ledger line and keeps the agent's legacy `books` in step.
pub async fn post(conn: &mut PgConnection, e: NewEntry<'_>) -> Result<Uuid, ApiError> {
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO stock.entry (agent_id, kind, subject, qty, order_id, amount, party, note, actor_kind, actor_id, actor_name)
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11) RETURNING id",
    )
    .bind(e.agent_id)
    .bind(e.kind)
    .bind(e.subject)
    .bind(e.qty)
    .bind(e.order_id)
    .bind(e.amount)
    .bind(e.party)
    .bind(e.note)
    .bind(e.actor.kind)
    .bind(&e.actor.id)
    .bind(&e.actor.name)
    .fetch_one(&mut *conn)
    .await?;
    refresh_books(conn, e.agent_id).await?;
    Ok(id)
}

/// Rewrites `public.agents.books` from the ledger, for the screens and reports
/// that still read it.
pub async fn refresh_books(conn: &mut PgConnection, agent_id: Uuid) -> Result<(), ApiError> {
    sqlx::query(
        "UPDATE public.agents SET books = coalesce((SELECT json_object_agg(subject, total) FROM
            (SELECT subject, sum(qty) AS total FROM stock.entry WHERE agent_id = $1 AND voided_at IS NULL GROUP BY subject HAVING sum(qty) <> 0) s), '{}'::json)
         WHERE id = $1",
    )
    .bind(agent_id)
    .execute(conn)
    .await?;
    Ok(())
}

pub async fn holdings(db: &PgPool, agent_id: Uuid) -> Result<BTreeMap<String, i64>, ApiError> {
    let rows: Vec<(String, i64)> = sqlx::query_as("SELECT subject, sum(qty)::bigint FROM stock.entry WHERE agent_id = $1 AND voided_at IS NULL GROUP BY subject HAVING sum(qty) <> 0 ORDER BY subject").bind(agent_id).fetch_all(db).await?;
    Ok(rows.into_iter().collect())
}

pub fn known_subject(s: &str) -> bool {
    SUBJECTS.contains(&s)
}

/// Records what an agent says they hold and compares it with the ledger.
pub async fn record_count(db: &PgPool, agent_id: Uuid, counted: BTreeMap<String, i64>, note: &str, actor_name: &str) -> Result<Value, ApiError> {
    for (s, n) in &counted {
        if !known_subject(s) {
            return Err(ApiError::bad(format!("{s} isn't a book we know")));
        }
        if *n < 0 || *n > 100_000 {
            return Err(ApiError::bad(format!("{s}: enter how many you hold (0 or more)")));
        }
    }
    let expected = holdings(db, agent_id).await?;
    let mut variance = BTreeMap::new();
    let mut subjects: Vec<&String> = counted.keys().chain(expected.keys()).collect();
    subjects.sort();
    subjects.dedup();
    for s in subjects {
        let d = counted.get(s).copied().unwrap_or(0) - expected.get(s).copied().unwrap_or(0);
        if d != 0 {
            variance.insert(s.clone(), d);
        }
    }
    let matches = variance.is_empty();
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO stock.count (agent_id, counted, expected, variance, note, status, actor_name, reviewed_by, reviewed_at)
         VALUES ($1,$2,$3,$4,$5,$6,$7, CASE WHEN $8 THEN 'system' END, CASE WHEN $8 THEN now() END) RETURNING id",
    )
    .bind(agent_id)
    .bind(json!(counted))
    .bind(json!(expected))
    .bind(json!(variance))
    .bind(note.trim())
    .bind(if matches { "accepted" } else { "open" })
    .bind(actor_name)
    .bind(matches)
    .fetch_one(db)
    .await?;
    Ok(json!({ "id": id, "matches": matches, "variance": variance }))
}

// ── Office views ────────────────────────────────────────────────────────────

#[handler]
async fn subject_list() -> Res {
    Ok(Reply::ok(SUBJECTS))
}

#[handler]
async fn summary(depot: &mut Depot) -> Res {
    let state = app(depot).clone();
    let rows: Vec<(Uuid, String, String, Option<String>, Option<i64>)> = sqlx::query_as(
        "SELECT a.id, a.fullname, a.state, e.subject, e.total FROM public.agents a
         LEFT JOIN (SELECT agent_id, subject, sum(qty)::bigint AS total FROM stock.entry WHERE voided_at IS NULL GROUP BY agent_id, subject HAVING sum(qty) <> 0) e ON e.agent_id = a.id
         ORDER BY lower(a.fullname), e.subject",
    )
    .fetch_all(&state.db)
    .await?;
    let mut agents: Vec<(Uuid, String, String, BTreeMap<String, i64>)> = Vec::new();
    let mut totals: BTreeMap<String, i64> = BTreeMap::new();
    for (id, name, st, subject, total) in rows {
        if agents.last().map(|a| a.0) != Some(id) {
            agents.push((id, name, st, BTreeMap::new()));
        }
        if let (Some(s), Some(t)) = (subject, total) {
            *totals.entry(s.clone()).or_default() += t;
            agents.last_mut().unwrap().3.insert(s, t);
        }
    }
    let open: Vec<(Uuid, i64)> = sqlx::query_as("SELECT agent_id, count(*) FROM stock.count WHERE status = 'open' GROUP BY agent_id").fetch_all(&state.db).await?;
    let open: BTreeMap<Uuid, i64> = open.into_iter().collect();
    let agents: Vec<Value> = agents
        .into_iter()
        .map(|(id, name, st, h)| {
            let total: i64 = h.values().sum();
            let negative = h.values().any(|v| *v < 0);
            json!({ "id": id, "name": name, "state": st, "holdings": h, "total": total, "negative": negative, "open_counts": open.get(&id).copied().unwrap_or(0) })
        })
        .collect();
    Ok(Reply::ok(json!({ "agents": agents, "totals": totals })))
}

#[derive(Serialize, FromRow)]
pub struct EntryRow {
    pub id: Uuid,
    pub agent_id: Uuid,
    pub agent: String,
    pub kind: String,
    pub subject: String,
    pub qty: i32,
    pub order_id: Option<Uuid>,
    pub amount: Option<i32>,
    pub party: String,
    pub note: String,
    pub actor_kind: String,
    pub actor_name: String,
    pub created_at: chrono::DateTime<chrono::Utc>,
    pub voided_at: Option<chrono::DateTime<chrono::Utc>>,
    pub void_reason: Option<String>,
}

pub const ENTRY_SELECT: &str = "SELECT e.id, e.agent_id, a.fullname AS agent, e.kind, e.subject, e.qty, e.order_id, e.amount, e.party, e.note, e.actor_kind, e.actor_name, e.created_at, e.voided_at, e.void_reason
    FROM stock.entry e JOIN public.agents a ON a.id = e.agent_id";

/// The `WHERE` for the ledger filters shared by the list and the export.
pub const ENTRY_FILTER: &str = " WHERE ($1::uuid IS NULL OR e.agent_id = $1) AND ($2 = '' OR e.kind = $2) AND ($3 = '' OR e.subject = $3)
    AND ($4::date IS NULL OR (e.created_at AT TIME ZONE 'Africa/Lagos')::date >= $4) AND ($5::date IS NULL OR (e.created_at AT TIME ZONE 'Africa/Lagos')::date <= $5)
    AND ($6 OR e.voided_at IS NULL)";

#[handler]
async fn list_entries(req: &mut Request, depot: &mut Depot) -> Res {
    let state = app(depot).clone();
    let (page, per, offset) = paging(req.query("page"), req.query("per_page"));
    let agent: Option<Uuid> = req.query::<String>("agent_id").and_then(|s| Uuid::parse_str(&s).ok());
    let kind = req.query::<String>("kind").unwrap_or_default();
    let subject = req.query::<String>("subject").unwrap_or_default();
    let from: Option<chrono::NaiveDate> = req.query::<String>("from").and_then(|s| s.parse().ok());
    let to: Option<chrono::NaiveDate> = req.query::<String>("to").and_then(|s| s.parse().ok());
    let voided = req.query::<bool>("voided").unwrap_or(true);
    let total: i64 = sqlx::query_scalar(&format!("SELECT count(*) FROM stock.entry e{ENTRY_FILTER}")).bind(agent).bind(&kind).bind(&subject).bind(from).bind(to).bind(voided).fetch_one(&state.db).await?;
    let rows: Vec<EntryRow> = sqlx::query_as(&format!("{ENTRY_SELECT}{ENTRY_FILTER} ORDER BY e.created_at DESC, e.id LIMIT $7 OFFSET $8"))
        .bind(agent)
        .bind(&kind)
        .bind(&subject)
        .bind(from)
        .bind(to)
        .bind(voided)
        .bind(per)
        .bind(offset)
        .fetch_all(&state.db)
        .await?;
    Ok(Reply::ok(json!({ "rows": rows, "total": total, "page": page, "per_page": per })))
}

#[derive(Deserialize)]
struct EntryBody {
    agent_id: Uuid,
    kind: String,
    subject: String,
    qty: i32,
    amount: Option<i32>,
    party: Option<String>,
    note: Option<String>,
}

#[handler]
async fn create_entry(req: &mut Request, depot: &mut Depot) -> Res {
    let state = app(depot).clone();
    let b: EntryBody = req.parse_json().await?;
    let subject = b.subject.trim();
    let note = b.note.unwrap_or_default().trim().to_string();
    if !known_subject(subject) {
        return Err(ApiError::bad("choose a book from the list"));
    }
    if b.qty == 0 || b.qty.abs() > 100_000 {
        return Err(ApiError::bad("enter how many books (not zero)"));
    }
    let qty = match b.kind.as_str() {
        "issued" => b.qty.abs(),
        "returned" | "direct_sale" => -b.qty.abs(),
        "adjustment" => {
            if note.is_empty() {
                return Err(ApiError::bad("an adjustment needs a reason"));
            }
            b.qty
        }
        _ => return Err(ApiError::bad("a manual line is issued, returned, direct_sale or adjustment")),
    };
    let exists: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM public.agents WHERE id = $1)").bind(b.agent_id).fetch_one(&state.db).await?;
    if !exists {
        return Err(ApiError::not_found("that agent doesn't exist"));
    }
    let who = auth::principal(depot)?.actor();
    let mut tx = state.db.begin().await?;
    let id = post(&mut tx, NewEntry { agent_id: b.agent_id, kind: &b.kind, subject, qty, order_id: None, amount: b.amount, party: b.party.as_deref().unwrap_or("").trim(), note: &note, actor: &who }).await?;
    tx.commit().await?;
    audit::log(&state.db, &who, "stock_entry", "agent", &b.agent_id.to_string(), json!({ "entry": id, "kind": b.kind, "subject": subject, "qty": qty })).await;
    Ok(Reply::ok(json!({ "id": id })))
}

#[derive(Deserialize)]
struct VoidBody {
    reason: String,
}

#[handler]
async fn void_entry(req: &mut Request, depot: &mut Depot) -> Res {
    let state = app(depot).clone();
    let id = req.param::<String>("id").and_then(|s| Uuid::parse_str(&s).ok()).ok_or_else(|| ApiError::bad("that isn't a valid id"))?;
    let b: VoidBody = req.parse_json().await?;
    let reason = b.reason.trim();
    if reason.is_empty() {
        return Err(ApiError::bad("say why this line is being voided"));
    }
    let who = auth::principal(depot)?.actor();
    let mut tx = state.db.begin().await?;
    let row: Option<(Uuid, String, Option<chrono::DateTime<chrono::Utc>>)> = sqlx::query_as("SELECT agent_id, kind, voided_at FROM stock.entry WHERE id = $1 FOR UPDATE").bind(id).fetch_optional(&mut *tx).await?;
    let Some((agent_id, kind, voided)) = row else {
        return Err(ApiError::not_found("that line doesn't exist"));
    };
    if voided.is_some() {
        return Err(ApiError::conflict("that line is already voided"));
    }
    if kind == "delivered" {
        return Err(ApiError::bad("a delivery line follows its order: reopen the order instead"));
    }
    sqlx::query("UPDATE stock.entry SET voided_at = now(), voided_by = $2, void_reason = $3 WHERE id = $1").bind(id).bind(&who.name).bind(reason).execute(&mut *tx).await?;
    refresh_books(&mut tx, agent_id).await?;
    tx.commit().await?;
    audit::log(&state.db, &who, "void_stock_entry", "agent", &agent_id.to_string(), json!({ "entry": id, "reason": reason })).await;
    Ok(Reply::done())
}

#[derive(Serialize, FromRow)]
pub struct CountRow {
    pub id: Uuid,
    pub agent_id: Uuid,
    pub agent: String,
    pub counted: Value,
    pub expected: Value,
    pub variance: Value,
    pub note: String,
    pub status: String,
    pub actor_name: String,
    pub created_at: chrono::DateTime<chrono::Utc>,
    pub reviewed_by: Option<String>,
    pub reviewed_at: Option<chrono::DateTime<chrono::Utc>>,
    pub review_note: Option<String>,
}

pub const COUNT_SELECT: &str = "SELECT c.id, c.agent_id, a.fullname AS agent, c.counted, c.expected, c.variance, c.note, c.status, c.actor_name, c.created_at, c.reviewed_by, c.reviewed_at, c.review_note
    FROM stock.count c JOIN public.agents a ON a.id = c.agent_id";

#[handler]
async fn list_counts(req: &mut Request, depot: &mut Depot) -> Res {
    let state = app(depot).clone();
    let (page, per, offset) = paging(req.query("page"), req.query("per_page"));
    let status = req.query::<String>("status").unwrap_or_default();
    let agent: Option<Uuid> = req.query::<String>("agent_id").and_then(|s| Uuid::parse_str(&s).ok());
    let filter = " WHERE ($1 = '' OR c.status = $1) AND ($2::uuid IS NULL OR c.agent_id = $2)";
    let total: i64 = sqlx::query_scalar(&format!("SELECT count(*) FROM stock.count c{filter}")).bind(&status).bind(agent).fetch_one(&state.db).await?;
    let rows: Vec<CountRow> = sqlx::query_as(&format!("{COUNT_SELECT}{filter} ORDER BY c.created_at DESC LIMIT $3 OFFSET $4")).bind(&status).bind(agent).bind(per).bind(offset).fetch_all(&state.db).await?;
    Ok(Reply::ok(json!({ "rows": rows, "total": total, "page": page, "per_page": per })))
}

#[derive(Deserialize)]
struct ReviewBody {
    action: String,
    note: Option<String>,
}

/// Accepting a count corrects the ledger to what the agent counted (one
/// adjustment per subject); dismissing leaves the ledger alone and says why.
#[handler]
async fn review_count(req: &mut Request, depot: &mut Depot) -> Res {
    let state = app(depot).clone();
    let id = req.param::<String>("id").and_then(|s| Uuid::parse_str(&s).ok()).ok_or_else(|| ApiError::bad("that isn't a valid id"))?;
    let b: ReviewBody = req.parse_json().await?;
    let note = b.note.unwrap_or_default().trim().to_string();
    let who = auth::principal(depot)?.actor();
    let mut tx = state.db.begin().await?;
    let row: Option<(Uuid, Value, String)> = sqlx::query_as("SELECT agent_id, variance, status FROM stock.count WHERE id = $1 FOR UPDATE").bind(id).fetch_optional(&mut *tx).await?;
    let Some((agent_id, variance, status)) = row else {
        return Err(ApiError::not_found("that count doesn't exist"));
    };
    if status != "open" {
        return Err(ApiError::conflict("that count has already been reviewed"));
    }
    let new_status = match b.action.as_str() {
        "accept" => {
            let reason = format!("Stocktake {}: {}", &id.to_string()[..8], if note.is_empty() { "accepted as counted" } else { &note });
            for (subject, d) in variance.as_object().cloned().unwrap_or_default() {
                let d = d.as_i64().unwrap_or(0) as i32;
                if d != 0 {
                    post(&mut tx, NewEntry { agent_id, kind: "adjustment", subject: &subject, qty: d, order_id: None, amount: None, party: "", note: &reason, actor: &who }).await?;
                }
            }
            "accepted"
        }
        "dismiss" => {
            if note.is_empty() {
                return Err(ApiError::bad("say why the difference is being dismissed"));
            }
            "dismissed"
        }
        _ => return Err(ApiError::bad("accept or dismiss")),
    };
    sqlx::query("UPDATE stock.count SET status = $2, reviewed_by = $3, reviewed_at = now(), review_note = $4 WHERE id = $1").bind(id).bind(new_status).bind(&who.name).bind(&note).execute(&mut *tx).await?;
    tx.commit().await?;
    audit::log(&state.db, &who, "review_count", "agent", &agent_id.to_string(), json!({ "count": id, "result": new_status, "note": note })).await;
    Ok(Reply::done())
}
