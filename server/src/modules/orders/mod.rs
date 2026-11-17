//! Orders pulled from the affiliate sites (and placed on storefronts): confirm,
//! hand to an agent, deliver, archive. Delivery is where accountability
//! starts: an order can only be delivered by an agent, with its books listed,
//! and the books leave that agent's stock in the ledger at the same moment.

use std::collections::BTreeMap;

use salvo::prelude::*;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sqlx::{postgres::PgArguments, query::QueryAs, FromRow, PgConnection, Postgres};
use uuid::Uuid;

use crate::{
    audit::{self, Actor},
    auth,
    error::{ApiError, Reply, Res},
    modules::{settings, stock},
    rules::{self, SUBJECTS},
    state::app,
    util::paging,
};

pub fn router() -> Router {
    Router::new()
        .get(list)
        .push(Router::with_path("{id}").get(show).patch(patch).delete(remove))
        .push(Router::with_path("{id}/confirm").post(confirm))
        .push(Router::with_path("{id}/assign").post(assign))
        .push(Router::with_path("{id}/unassign").post(unassign))
        .push(Router::with_path("{id}/archive").post(archive))
        .push(Router::with_path("{id}/unarchive").post(unarchive))
        .push(Router::with_path("{id}/deliver").post(deliver))
        .push(Router::with_path("{id}/reopen").post(reopen))
        .push(Router::with_path("{id}/fail").post(fail))
}

#[handler]
pub async fn subjects() -> Res {
    Ok(Reply::ok(SUBJECTS))
}

#[derive(Serialize, FromRow)]
pub struct OrderRow {
    pub id: Uuid,
    pub number: String,
    pub source: String,
    pub email: Option<String>,
    pub fullname: Option<String>,
    pub phone: Option<String>,
    pub item: String,
    pub order_amount: i32,
    pub address: Option<String>,
    pub state: String,
    pub delivery_status: Option<String>,
    pub delivery_cost: Option<i32>,
    pub office_charge: Option<i32>,
    pub books: Option<Value>,
    pub assigned_on: Option<chrono::DateTime<chrono::Utc>>,
    pub confirmed_on: Option<chrono::DateTime<chrono::Utc>>,
    pub delivered_on: Option<chrono::DateTime<chrono::Utc>>,
    pub archived_on: Option<chrono::DateTime<chrono::Utc>>,
    pub created_at: Option<chrono::DateTime<chrono::Utc>>,
    pub agent_id: Option<Uuid>,
    pub agent_name: Option<String>,
    pub agent_state: Option<String>,
    pub failed_reason: Option<String>,
    pub agent_note: Option<String>,
    pub note: Option<String>,
    pub earning: Option<i64>,
    /// "unpaid", "processing" or "paid": whether the agent has turned in this order's money (meaningful once delivered).
    pub payment_status: String,
    pub paid_on: Option<chrono::DateTime<chrono::Utc>>,
    /// What the agent turns in for it: the amount less their delivery pay. Only for delivered orders.
    pub amount_due: Option<i64>,
    /// What was actually turned in, once it has been.
    pub paid_amount: Option<i32>,
    pub payment_method: Option<String>,
    pub payment_reference: Option<String>,
}

pub const ORDER_SELECT: &str = "SELECT o._id AS id, o.id AS number, o.source, o.email, o.fullname, o.phone, o.item, o.order_amount, o.address, o.state, o.delivery_status, o.delivery_cost, o.office_charge,
    o.books::jsonb AS books, o.assigned_on, o.confirmed_on, o.delivered_on, o.archived_on, o.created_at, o.agent_id, a.fullname AS agent_name, a.state AS agent_state, o.failed_reason, o.agent_note, o.note,
    CASE WHEN o.delivery_status = 'delivered' THEN public.affiliate_order_earning(o.order_amount, o.books, o.office_charge, o.delivery_cost)::bigint END AS earning,
    o.payment_status, o.paid_on, CASE WHEN o.delivery_status = 'delivered' THEN greatest(o.order_amount - greatest(coalesce(o.delivery_cost, 0), 0), 0)::bigint END AS amount_due,
    pro.amount AS paid_amount, pr.method AS payment_method, pr.reference AS payment_reference
    FROM public.orders o LEFT JOIN public.agents a ON a.id = o.agent_id
    LEFT JOIN payments.remittance pr ON pr.id = o.payment_id AND o.payment_status = 'paid'
    LEFT JOIN payments.remittance_order pro ON pro.remittance_id = pr.id AND pro.order_id = o._id";

#[derive(Default)]
pub struct OrderFilter {
    q: String,
    sources: String,
    state: String,
    status: String,
    confirmed: Option<bool>,
    assigned: Option<bool>,
    archived: bool,
    agent: Option<Uuid>,
    from: Option<chrono::NaiveDate>,
    to: Option<chrono::NaiveDate>,
    /// unpaid, processing or paid (delivered orders only).
    payment: String,
    /// Delivered on or after / on or before this Lagos day.
    delivered_from: Option<chrono::NaiveDate>,
    delivered_to: Option<chrono::NaiveDate>,
}

pub const ORDER_WHERE: &str = " WHERE ($1 = '' OR o.fullname ILIKE '%' || $1 || '%' OR o.email ILIKE '%' || $1 || '%' OR o.id = $1 OR o.address ILIKE '%' || $1 || '%' OR (length(regexp_replace($1, '\\D', '', 'g')) >= 3 AND o.phone_digits LIKE '%' || right(regexp_replace($1, '\\D', '', 'g'), 10) || '%'))
    AND ($2 = '' OR lower(o.source) = ANY (string_to_array(lower($2), ',')))
    AND ($3 = '' OR o.state = $3)
    AND ($4 = '' OR coalesce(o.delivery_status, 'pending') = $4)
    AND ($5::boolean IS NULL OR (o.confirmed_on IS NOT NULL) = $5)
    AND ($6::boolean IS NULL OR (o.agent_id IS NOT NULL) = $6)
    AND ((o.archived_on IS NOT NULL) = $7)
    AND ($8::uuid IS NULL OR o.agent_id = $8)
    AND ($9::date IS NULL OR (o.created_at AT TIME ZONE 'Africa/Lagos')::date >= $9)
    AND ($10::date IS NULL OR (o.created_at AT TIME ZONE 'Africa/Lagos')::date <= $10)
    AND ($11 = '' OR (o.delivery_status = 'delivered' AND o.payment_status = $11))
    AND ($12::date IS NULL OR (coalesce(o.delivered_on, o.created_at) AT TIME ZONE 'Africa/Lagos')::date >= $12)
    AND ($13::date IS NULL OR (coalesce(o.delivered_on, o.created_at) AT TIME ZONE 'Africa/Lagos')::date <= $13)";

impl OrderFilter {
    pub fn from_request(req: &Request) -> Self {
        let s = |k: &str| req.query::<String>(k).unwrap_or_default().trim().to_string();
        Self {
            q: s("q"),
            sources: s("source"),
            state: s("state"),
            status: s("status"),
            confirmed: req.query::<bool>("confirmed"),
            assigned: req.query::<bool>("assigned"),
            archived: req.query::<bool>("archived").unwrap_or(false),
            agent: req.query::<String>("agent_id").and_then(|v| Uuid::parse_str(&v).ok()),
            from: req.query::<String>("from").and_then(|v| v.parse().ok()),
            to: req.query::<String>("to").and_then(|v| v.parse().ok()),
            payment: Some(s("payment")).filter(|p| matches!(p.as_str(), "unpaid" | "processing" | "paid")).unwrap_or_default(),
            delivered_from: req.query::<String>("delivered_from").and_then(|v| v.parse().ok()),
            delivered_to: req.query::<String>("delivered_to").and_then(|v| v.parse().ok()),
        }
    }

    pub fn bind<'q, O>(&'q self, q: QueryAs<'q, Postgres, O, PgArguments>) -> QueryAs<'q, Postgres, O, PgArguments> {
        q.bind(&self.q).bind(&self.sources).bind(&self.state).bind(&self.status).bind(self.confirmed).bind(self.assigned).bind(self.archived).bind(self.agent).bind(self.from).bind(self.to).bind(&self.payment).bind(self.delivered_from).bind(self.delivered_to)
    }
}

#[handler]
async fn list(req: &mut Request, depot: &mut Depot) -> Res {
    let state = app(depot).clone();
    let (page, per, offset) = paging(req.query("page"), req.query("per_page"));
    let f = OrderFilter::from_request(req);
    let (total,): (i64,) = f.bind(sqlx::query_as(&format!("SELECT count(*) FROM public.orders o{ORDER_WHERE}"))).fetch_one(&state.db).await?;
    let rows: Vec<OrderRow> = f.bind(sqlx::query_as(&format!("{ORDER_SELECT}{ORDER_WHERE} ORDER BY o.created_at DESC, o._id LIMIT {per} OFFSET {offset}"))).fetch_all(&state.db).await?;
    Ok(Reply::ok(json!({ "rows": rows, "total": total, "page": page, "per_page": per })))
}

fn order_id(req: &Request) -> Result<Uuid, ApiError> {
    req.param::<String>("id").and_then(|s| Uuid::parse_str(&s).ok()).ok_or_else(|| ApiError::bad("that isn't a valid order id"))
}

pub async fn fetch(db: &sqlx::PgPool, id: Uuid) -> Result<OrderRow, ApiError> {
    sqlx::query_as(&format!("{ORDER_SELECT} WHERE o._id = $1")).bind(id).fetch_optional(db).await?.ok_or_else(|| ApiError::not_found("that order doesn't exist"))
}

#[handler]
async fn show(req: &mut Request, depot: &mut Depot) -> Res {
    let state = app(depot).clone();
    let order = fetch(&state.db, order_id(req)?).await?;
    let entries: Vec<stock::EntryRow> = sqlx::query_as(&format!("{} WHERE e.order_id = $1 ORDER BY e.created_at", stock::ENTRY_SELECT)).bind(order.id).fetch_all(&state.db).await?;
    Ok(Reply::ok(json!({ "order": order, "ledger": entries })))
}

/// Validates a book list: known subjects, whole numbers.
pub fn clean_books(v: &Value) -> Result<BTreeMap<String, i64>, ApiError> {
    let m = v.as_object().ok_or_else(|| ApiError::bad("books is a list of subject and count"))?;
    let mut out = BTreeMap::new();
    for (k, n) in m {
        let n = n.as_i64().ok_or_else(|| ApiError::bad(format!("{k}: enter a whole number")))?;
        if !SUBJECTS.contains(&k.as_str()) {
            return Err(ApiError::bad(format!("{k} isn't a book we know")));
        }
        if !(0..=1000).contains(&n) {
            return Err(ApiError::bad(format!("{k}: enter 0 to 1000")));
        }
        if n > 0 {
            out.insert(k.clone(), n);
        }
    }
    Ok(out)
}

#[derive(Deserialize)]
struct Patch {
    address: Option<String>,
    state: Option<String>,
    item: Option<String>,
    order_amount: Option<i32>,
    office_charge: Option<i32>,
    delivery_cost: Option<i32>,
    books: Option<Value>,
    note: Option<String>,
}

#[handler]
async fn patch(req: &mut Request, depot: &mut Depot) -> Res {
    let state = app(depot).clone();
    let id = order_id(req)?;
    let p: Patch = req.parse_json().await?;
    let who = auth::principal(depot)?.actor();
    let mut tx = state.db.begin().await?;
    let cur: Option<(Option<String>, String)> = sqlx::query_as("SELECT delivery_status, payment_status FROM public.orders WHERE _id = $1 FOR UPDATE").bind(id).fetch_optional(&mut *tx).await?;
    let Some((status, payment)) = cur else {
        return Err(ApiError::not_found("that order doesn't exist"));
    };
    if payment == "processing" && p.delivery_cost.is_some() {
        return Err(ApiError::conflict("the agent is paying for this order right now, so its delivery pay can't change until that payment finishes"));
    }
    let delivered = status.as_deref() == Some("delivered");
    if delivered && (p.address.is_some() || p.state.is_some() || p.item.is_some() || p.order_amount.is_some() || p.books.is_some() || p.office_charge.is_some()) {
        return Err(ApiError::bad("a delivered order can only change its delivery cost and note; reopen it first"));
    }
    for (name, v) in [("delivery cost", p.delivery_cost), ("office charge", p.office_charge), ("amount", p.order_amount)] {
        if let Some(n) = v {
            if !(0..=10_000_000).contains(&n) {
                return Err(ApiError::bad(format!("the {name} must be a whole number of naira")));
            }
        }
    }
    let st = match &p.state {
        Some(s) => Some(rules::canonical_state(s).map(str::to_string).ok_or_else(|| ApiError::bad("choose a state from the list"))?),
        None => None,
    };
    let books = match &p.books {
        Some(b) => Some(json!(clean_books(b)?)),
        None => None,
    };
    // A new amount brings the office's cut with it, unless the cut was set too.
    let office = match (p.office_charge, p.order_amount) {
        (Some(c), _) => Some(c),
        (None, Some(a)) => Some(rules::office_charge(a as i64, settings::get_i64(&state.db, "office_rate", 10).await) as i32),
        _ => None,
    };
    sqlx::query(
        "UPDATE public.orders SET address = coalesce($2, address), state = coalesce($3, state), item = coalesce($4, item), order_amount = coalesce($5, order_amount),
             office_charge = coalesce($6, office_charge), delivery_cost = coalesce($7, delivery_cost), books = coalesce($8::json, books), note = coalesce($9, note), updated_at = now()
         WHERE _id = $1",
    )
    .bind(id)
    .bind(p.address.as_deref().map(str::trim))
    .bind(st)
    .bind(p.item.as_deref().map(str::trim))
    .bind(p.order_amount)
    .bind(office)
    .bind(p.delivery_cost)
    .bind(books.map(|b| b.to_string()))
    .bind(p.note.as_deref().map(str::trim))
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    audit::log(&state.db, &who, "update_order", "order", &id.to_string(), json!({})).await;
    Ok(Reply::ok(fetch(&state.db, id).await?))
}

async fn simple(depot: &Depot, id: Uuid, action: &str, sql: &str) -> Res {
    let state = app(depot);
    let n = sqlx::query(sql).bind(id).execute(&state.db).await?.rows_affected();
    if n == 0 {
        return Err(ApiError::not_found("that order doesn't exist, or can't be changed now"));
    }
    audit::log(&state.db, &auth::principal(depot)?.actor(), action, "order", &id.to_string(), json!({})).await;
    Ok(Reply::ok(fetch(&state.db, id).await?))
}

#[handler]
async fn confirm(req: &mut Request, depot: &mut Depot) -> Res {
    simple(depot, order_id(req)?, "confirm_order", "UPDATE public.orders SET confirmed_on = coalesce(confirmed_on, now()), updated_at = now() WHERE _id = $1 AND archived_on IS NULL").await
}

#[handler]
async fn archive(req: &mut Request, depot: &mut Depot) -> Res {
    simple(depot, order_id(req)?, "archive_order", "UPDATE public.orders SET archived_on = now(), updated_at = now() WHERE _id = $1 AND archived_on IS NULL AND coalesce(delivery_status, 'pending') <> 'delivered'").await
}

#[handler]
async fn unarchive(req: &mut Request, depot: &mut Depot) -> Res {
    simple(depot, order_id(req)?, "unarchive_order", "UPDATE public.orders SET archived_on = NULL, updated_at = now() WHERE _id = $1 AND archived_on IS NOT NULL").await
}

#[handler]
async fn unassign(req: &mut Request, depot: &mut Depot) -> Res {
    simple(depot, order_id(req)?, "unassign_order", "UPDATE public.orders SET agent_id = NULL, assigned_on = NULL, updated_at = now() WHERE _id = $1 AND coalesce(delivery_status, 'pending') <> 'delivered'").await
}

#[derive(Deserialize)]
struct AssignBody {
    agent_id: Uuid,
}

#[handler]
async fn assign(req: &mut Request, depot: &mut Depot) -> Res {
    let state = app(depot).clone();
    let id = order_id(req)?;
    let b: AssignBody = req.parse_json().await?;
    let who = auth::principal(depot)?.actor();
    let n = sqlx::query(
        "UPDATE public.orders SET agent_id = $2, assigned_on = now(), updated_at = now() WHERE _id = $1 AND archived_on IS NULL AND coalesce(delivery_status, 'pending') <> 'delivered' AND EXISTS (SELECT 1 FROM public.agents WHERE id = $2)",
    )
    .bind(id)
    .bind(b.agent_id)
    .execute(&state.db)
    .await?
    .rows_affected();
    if n == 0 {
        return Err(ApiError::bad("that order can't be handed over now (is the agent right, and is it still open?)"));
    }
    audit::log(&state.db, &who, "assign_order", "order", &id.to_string(), json!({ "agent": b.agent_id })).await;
    Ok(Reply::ok(fetch(&state.db, id).await?))
}

#[handler]
async fn remove(req: &mut Request, depot: &mut Depot) -> Res {
    let state = app(depot).clone();
    let id = order_id(req)?;
    let n = sqlx::query("DELETE FROM public.orders WHERE _id = $1 AND coalesce(delivery_status, 'pending') <> 'delivered'").bind(id).execute(&state.db).await?.rows_affected();
    if n == 0 {
        return Err(ApiError::bad("that order doesn't exist or is delivered (archive it instead)"));
    }
    audit::log(&state.db, &auth::principal(depot)?.actor(), "delete_order", "order", &id.to_string(), json!({})).await;
    Ok(Reply::done())
}

// ── Delivery ────────────────────────────────────────────────────────────────

/// Marks an order delivered and takes its books off the agent's stock, in one
/// transaction. `only_agent` restricts it to that agent's own orders (the
/// portal); the office passes `None`.
pub async fn mark_delivered(conn: &mut PgConnection, id: Uuid, delivery_cost: Option<i32>, actor: &Actor, only_agent: Option<Uuid>) -> Result<(), ApiError> {
    let row: Option<(Option<Uuid>, Option<Value>, Option<String>, Option<chrono::DateTime<chrono::Utc>>)> =
        sqlx::query_as("SELECT agent_id, books::jsonb, delivery_status, archived_on FROM public.orders WHERE _id = $1 FOR UPDATE").bind(id).fetch_optional(&mut *conn).await?;
    let Some((agent, books, status, archived)) = row else {
        return Err(ApiError::not_found("that order doesn't exist"));
    };
    if let Some(a) = only_agent {
        if agent != Some(a) {
            return Err(ApiError::not_found("that order isn't yours"));
        }
    }
    if status.as_deref() == Some("delivered") {
        return Err(ApiError::conflict("this order is already delivered"));
    }
    if archived.is_some() {
        return Err(ApiError::bad("an archived order can't be delivered"));
    }
    let Some(agent) = agent else {
        return Err(ApiError::bad("hand the order to an agent first: books leave an agent's stock when it's delivered"));
    };
    let books = clean_books(&books.unwrap_or(json!({})))?;
    if books.is_empty() {
        return Err(ApiError::bad("list the books in this order before marking it delivered"));
    }
    if let Some(c) = delivery_cost {
        if !(0..=10_000_000).contains(&c) {
            return Err(ApiError::bad("the delivery cost must be a whole number of naira"));
        }
    }
    for (subject, n) in &books {
        stock::post(conn, stock::NewEntry { agent_id: agent, kind: "delivered", subject, qty: -(*n as i32), order_id: Some(id), amount: None, party: "", note: "", actor }).await?;
    }
    sqlx::query("UPDATE public.orders SET delivery_status = 'delivered', delivered_on = now(), failed_reason = NULL, delivery_cost = coalesce($2, delivery_cost), confirmed_on = coalesce(confirmed_on, now()), updated_at = now() WHERE _id = $1")
        .bind(id)
        .bind(delivery_cost)
        .execute(conn)
        .await?;
    Ok(())
}

/// Puts a delivered or failed order back to pending, voiding the books that left stock.
pub async fn reopen_order(conn: &mut PgConnection, id: Uuid, actor: &Actor) -> Result<(), ApiError> {
    let row: Option<(Option<Uuid>, Option<String>, String)> = sqlx::query_as("SELECT agent_id, delivery_status, payment_status FROM public.orders WHERE _id = $1 FOR UPDATE").bind(id).fetch_optional(&mut *conn).await?;
    let Some((agent, status, payment)) = row else {
        return Err(ApiError::not_found("that order doesn't exist"));
    };
    if status.as_deref().unwrap_or("pending") == "pending" {
        return Err(ApiError::conflict("this order is already open"));
    }
    if payment != "unpaid" {
        return Err(ApiError::conflict(if payment == "paid" { "this order's money has been turned in. Mark it unpaid first, then reopen it" } else { "the agent is paying for this order right now. Wait for that payment, or cancel it, then reopen" }));
    }
    sqlx::query("UPDATE stock.entry SET voided_at = now(), voided_by = $2, void_reason = 'Order reopened' WHERE order_id = $1 AND kind = 'delivered' AND voided_at IS NULL").bind(id).bind(&actor.name).execute(&mut *conn).await?;
    if let Some(a) = agent {
        stock::refresh_books(conn, a).await?;
    }
    sqlx::query("UPDATE public.orders SET delivery_status = 'pending', delivered_on = NULL, failed_reason = NULL, updated_at = now() WHERE _id = $1").bind(id).execute(conn).await?;
    Ok(())
}

pub async fn mark_failed(conn: &mut PgConnection, id: Uuid, reason: &str, only_agent: Option<Uuid>) -> Result<(), ApiError> {
    let reason = reason.trim();
    if reason.is_empty() || reason.len() > 300 {
        return Err(ApiError::bad("say why it couldn't be delivered (300 characters at most)"));
    }
    let q = "UPDATE public.orders SET delivery_status = 'failed', failed_reason = $2, updated_at = now() WHERE _id = $1 AND coalesce(delivery_status, 'pending') = 'pending' AND agent_id IS NOT NULL AND ($3::uuid IS NULL OR agent_id = $3)";
    let n = sqlx::query(q).bind(id).bind(reason).bind(only_agent).execute(conn).await?.rows_affected();
    if n == 0 {
        return Err(ApiError::bad("only an open order that is with an agent can be marked as failed"));
    }
    Ok(())
}

#[derive(Deserialize, Default)]
struct DeliverBody {
    delivery_cost: Option<i32>,
}

#[handler]
async fn deliver(req: &mut Request, depot: &mut Depot) -> Res {
    let state = app(depot).clone();
    let id = order_id(req)?;
    let b: DeliverBody = req.parse_json().await.unwrap_or_default();
    let who = auth::principal(depot)?.actor();
    let mut tx = state.db.begin().await?;
    mark_delivered(&mut tx, id, b.delivery_cost, &who, None).await?;
    tx.commit().await?;
    audit::log(&state.db, &who, "deliver_order", "order", &id.to_string(), json!({ "delivery_cost": b.delivery_cost })).await;
    Ok(Reply::ok(fetch(&state.db, id).await?))
}

#[handler]
async fn reopen(req: &mut Request, depot: &mut Depot) -> Res {
    let state = app(depot).clone();
    let id = order_id(req)?;
    let who = auth::principal(depot)?.actor();
    let mut tx = state.db.begin().await?;
    reopen_order(&mut tx, id, &who).await?;
    tx.commit().await?;
    audit::log(&state.db, &who, "reopen_order", "order", &id.to_string(), json!({})).await;
    Ok(Reply::ok(fetch(&state.db, id).await?))
}

#[derive(Deserialize)]
struct FailBody {
    reason: String,
}

#[handler]
async fn fail(req: &mut Request, depot: &mut Depot) -> Res {
    let state = app(depot).clone();
    let id = order_id(req)?;
    let b: FailBody = req.parse_json().await?;
    let mut tx = state.db.begin().await?;
    mark_failed(&mut tx, id, &b.reason, None).await?;
    tx.commit().await?;
    audit::log(&state.db, &auth::principal(depot)?.actor(), "fail_order", "order", &id.to_string(), json!({ "reason": b.reason })).await;
    Ok(Reply::ok(fetch(&state.db, id).await?))
}
