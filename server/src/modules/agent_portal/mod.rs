//! What a signed-in agent can see and do: their own orders and stock, nothing
//! else. They mark orders delivered or failed, record direct sales, and count
//! what they hold; the office reviews any difference.

use std::collections::BTreeMap;

use salvo::prelude::*;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sqlx::FromRow;
use uuid::Uuid;

use crate::{
    audit, auth,
    error::{ApiError, Reply, Res},
    modules::{exports, orders, payments, stock},
    state::app,
    util::paging,
};

pub fn router() -> Router {
    Router::new()
        .push(Router::with_path("summary").get(summary))
        .push(Router::with_path("subjects").get(subject_list))
        .push(Router::with_path("orders").get(list_orders))
        .push(Router::with_path("orders/{id}").get(show_order))
        .push(Router::with_path("orders/{id}/deliver").post(deliver))
        .push(Router::with_path("orders/{id}/fail").post(fail))
        .push(Router::with_path("orders/{id}/note").post(save_note))
        .push(Router::with_path("sales").post(record_sale))
        .push(Router::with_path("payments").push(payments::agent::router()))
        .push(Router::with_path("ledger").get(ledger))
        .push(Router::with_path("counts").get(counts).post(create_count))
        .push(Router::with_path("export/orders.csv").get(export_orders))
        .push(Router::with_path("export/ledger.csv").get(export_ledger))
}

/// An order as its agent sees it: no office cut, no affiliate earning.
#[derive(Serialize, FromRow)]
struct AgentOrder {
    id: Uuid,
    number: String,
    fullname: Option<String>,
    phone: Option<String>,
    item: String,
    order_amount: i32,
    address: Option<String>,
    state: String,
    delivery_status: Option<String>,
    delivery_cost: Option<i32>,
    books: Option<Value>,
    assigned_on: Option<chrono::DateTime<chrono::Utc>>,
    delivered_on: Option<chrono::DateTime<chrono::Utc>>,
    failed_reason: Option<String>,
    agent_note: Option<String>,
    payment_status: String,
    paid_on: Option<chrono::DateTime<chrono::Utc>>,
    /// What to turn in for it once delivered: the amount less your delivery pay.
    amount_due: Option<i64>,
}

const ORDER_SELECT: &str = "SELECT o._id AS id, o.id AS number, o.fullname, o.phone, o.item, o.order_amount, o.address, o.state, coalesce(o.delivery_status, 'pending') AS delivery_status, o.delivery_cost,
    o.books::jsonb AS books, o.assigned_on, o.delivered_on, o.failed_reason, o.agent_note,
    o.payment_status, o.paid_on, CASE WHEN o.delivery_status = 'delivered' THEN greatest(o.order_amount - greatest(coalesce(o.delivery_cost, 0), 0), 0)::bigint END AS amount_due FROM public.orders o";

fn order_id(req: &Request) -> Result<Uuid, ApiError> {
    req.param::<String>("id").and_then(|s| Uuid::parse_str(&s).ok()).ok_or_else(|| ApiError::bad("that isn't a valid order id"))
}

#[handler]
async fn subject_list() -> Res {
    Ok(Reply::ok(crate::rules::SUBJECTS))
}

#[handler]
async fn summary(depot: &mut Depot) -> Res {
    let state = app(depot).clone();
    let me = auth::agent(depot)?.clone();
    let holdings = stock::holdings(&state.db, me.agent_id).await?;
    let (pending, delivered, failed, pay): (i64, i64, i64, i64) = sqlx::query_as(
        "SELECT count(*) FILTER (WHERE coalesce(delivery_status,'pending') = 'pending'), count(*) FILTER (WHERE delivery_status = 'delivered'), count(*) FILTER (WHERE delivery_status = 'failed'),
                coalesce(sum(delivery_cost) FILTER (WHERE delivery_status = 'delivered'), 0)::bigint
         FROM public.orders WHERE agent_id = $1 AND archived_on IS NULL",
    )
    .bind(me.agent_id)
    .fetch_one(&state.db)
    .await?;
    let last_count: Option<(Uuid, String, chrono::DateTime<chrono::Utc>)> = sqlx::query_as("SELECT id, status, created_at FROM stock.count WHERE agent_id = $1 ORDER BY created_at DESC LIMIT 1").bind(me.agent_id).fetch_optional(&state.db).await?;
    let sold: Option<i64> = sqlx::query_scalar("SELECT sum(-qty)::bigint FROM stock.entry WHERE agent_id = $1 AND kind = 'direct_sale' AND voided_at IS NULL").bind(me.agent_id).fetch_one(&state.db).await?;
    Ok(Reply::ok(json!({
        "agent": me,
        "holdings": holdings,
        "orders": { "pending": pending, "delivered": delivered, "failed": failed },
        "delivery_pay": pay,
        "sold_direct": sold.unwrap_or(0),
        "money": payments::agent_money(&state.db, me.agent_id).await?,
        "last_count": last_count.map(|(id, status, at)| json!({ "id": id, "status": status, "at": at })),
    })))
}

#[handler]
async fn list_orders(req: &mut Request, depot: &mut Depot) -> Res {
    let state = app(depot).clone();
    let me = auth::agent(depot)?.clone();
    let (page, per, offset) = paging(req.query("page"), req.query("per_page"));
    let status = req.query::<String>("status").unwrap_or_default();
    let q = req.query::<String>("q").unwrap_or_default();
    let payment = req.query::<String>("payment").unwrap_or_default();
    let filter = " WHERE o.agent_id = $1 AND o.archived_on IS NULL AND ($2 = '' OR coalesce(o.delivery_status,'pending') = $2) AND ($3 = '' OR o.fullname ILIKE '%' || $3 || '%' OR o.address ILIKE '%' || $3 || '%' OR o.id = $3)
        AND ($4 = '' OR (o.delivery_status = 'delivered' AND o.payment_status = $4))";
    let (total,): (i64,) = sqlx::query_as(&format!("SELECT count(*) FROM public.orders o{filter}")).bind(me.agent_id).bind(&status).bind(q.trim()).bind(&payment).fetch_one(&state.db).await?;
    let rows: Vec<AgentOrder> = sqlx::query_as(&format!("{ORDER_SELECT}{filter} ORDER BY (coalesce(o.delivery_status,'pending') = 'pending') DESC, o.assigned_on DESC NULLS LAST, o._id LIMIT $5 OFFSET $6"))
        .bind(me.agent_id)
        .bind(&status)
        .bind(q.trim())
        .bind(&payment)
        .bind(per)
        .bind(offset)
        .fetch_all(&state.db)
        .await?;
    Ok(Reply::ok(json!({ "rows": rows, "total": total, "page": page, "per_page": per })))
}

async fn fetch_own(db: &sqlx::PgPool, agent: Uuid, id: Uuid) -> Result<AgentOrder, ApiError> {
    sqlx::query_as(&format!("{ORDER_SELECT} WHERE o._id = $1 AND o.agent_id = $2")).bind(id).bind(agent).fetch_optional(db).await?.ok_or_else(|| ApiError::not_found("that order isn't yours"))
}

#[handler]
async fn show_order(req: &mut Request, depot: &mut Depot) -> Res {
    let state = app(depot).clone();
    let me = auth::agent(depot)?.clone();
    Ok(Reply::ok(fetch_own(&state.db, me.agent_id, order_id(req)?).await?))
}

#[handler]
async fn deliver(req: &mut Request, depot: &mut Depot) -> Res {
    let state = app(depot).clone();
    let me = auth::agent(depot)?.clone();
    let id = order_id(req)?;
    let who = auth::principal(depot)?.actor();
    let mut tx = state.db.begin().await?;
    // Their pay for the delivery is the office's to set, not theirs.
    orders::mark_delivered(&mut tx, id, None, &who, Some(me.agent_id)).await?;
    tx.commit().await?;
    audit::log(&state.db, &who, "deliver_order", "order", &id.to_string(), json!({})).await;
    Ok(Reply::ok(fetch_own(&state.db, me.agent_id, id).await?))
}

#[derive(Deserialize)]
struct FailBody {
    reason: String,
}

#[handler]
async fn fail(req: &mut Request, depot: &mut Depot) -> Res {
    let state = app(depot).clone();
    let me = auth::agent(depot)?.clone();
    let id = order_id(req)?;
    let b: FailBody = req.parse_json().await?;
    let mut tx = state.db.begin().await?;
    orders::mark_failed(&mut tx, id, &b.reason, Some(me.agent_id)).await?;
    tx.commit().await?;
    audit::log(&state.db, &auth::principal(depot)?.actor(), "fail_order", "order", &id.to_string(), json!({ "reason": b.reason })).await;
    Ok(Reply::ok(fetch_own(&state.db, me.agent_id, id).await?))
}

#[derive(Deserialize)]
struct NoteBody {
    note: String,
}

#[handler]
async fn save_note(req: &mut Request, depot: &mut Depot) -> Res {
    let state = app(depot).clone();
    let me = auth::agent(depot)?.clone();
    let id = order_id(req)?;
    let b: NoteBody = req.parse_json().await?;
    if b.note.len() > 500 {
        return Err(ApiError::bad("keep the note under 500 characters"));
    }
    let n = sqlx::query("UPDATE public.orders SET agent_note = $3, updated_at = now() WHERE _id = $1 AND agent_id = $2").bind(id).bind(me.agent_id).bind(b.note.trim()).execute(&state.db).await?.rows_affected();
    if n == 0 {
        return Err(ApiError::not_found("that order isn't yours"));
    }
    Ok(Reply::ok(fetch_own(&state.db, me.agent_id, id).await?))
}

#[derive(Deserialize)]
struct SaleBody {
    items: BTreeMap<String, i32>,
    amount: Option<i32>,
    party: Option<String>,
    note: Option<String>,
}

/// Books sold directly, outside an order. The ledger line carries who bought
/// and what was taken, so the office can reconcile the money.
#[handler]
async fn record_sale(req: &mut Request, depot: &mut Depot) -> Res {
    let state = app(depot).clone();
    let me = auth::agent(depot)?.clone();
    let b: SaleBody = req.parse_json().await?;
    let items: Vec<(&String, i32)> = b.items.iter().filter(|(_, n)| **n != 0).map(|(k, n)| (k, *n)).collect();
    if items.is_empty() {
        return Err(ApiError::bad("enter how many books you sold"));
    }
    for (s, n) in &items {
        if !stock::known_subject(s) {
            return Err(ApiError::bad(format!("{s} isn't a book we know")));
        }
        if !(1..=10_000).contains(n) {
            return Err(ApiError::bad(format!("{s}: enter 1 or more")));
        }
    }
    let party = b.party.unwrap_or_default().trim().to_string();
    if party.is_empty() {
        return Err(ApiError::bad("say who bought the books"));
    }
    if let Some(a) = b.amount {
        if !(0..=10_000_000).contains(&a) {
            return Err(ApiError::bad("the amount must be a whole number of naira"));
        }
    }
    let who = auth::principal(depot)?.actor();
    let note = b.note.unwrap_or_default();
    let mut tx = state.db.begin().await?;
    for (i, (subject, n)) in items.iter().enumerate() {
        // The money is recorded once, on the first line.
        stock::post(&mut tx, stock::NewEntry { agent_id: me.agent_id, kind: "direct_sale", subject, qty: -*n, order_id: None, amount: if i == 0 { b.amount } else { None }, party: &party, note: note.trim(), actor: &who }).await?;
    }
    tx.commit().await?;
    audit::log(&state.db, &who, "direct_sale", "agent", &me.agent_id.to_string(), json!({ "items": b.items, "amount": b.amount, "party": party })).await;
    Ok(Reply::ok(json!({ "holdings": stock::holdings(&state.db, me.agent_id).await? })))
}

#[handler]
async fn ledger(req: &mut Request, depot: &mut Depot) -> Res {
    let state = app(depot).clone();
    let me = auth::agent(depot)?.clone();
    let (page, per, offset) = paging(req.query("page"), req.query("per_page"));
    let (total,): (i64,) = sqlx::query_as("SELECT count(*) FROM stock.entry WHERE agent_id = $1").bind(me.agent_id).fetch_one(&state.db).await?;
    let rows: Vec<stock::EntryRow> = sqlx::query_as(&format!("{} WHERE e.agent_id = $1 ORDER BY e.created_at DESC LIMIT $2 OFFSET $3", stock::ENTRY_SELECT)).bind(me.agent_id).bind(per).bind(offset).fetch_all(&state.db).await?;
    Ok(Reply::ok(json!({ "rows": rows, "total": total, "page": page, "per_page": per })))
}

#[handler]
async fn counts(depot: &mut Depot) -> Res {
    let state = app(depot).clone();
    let me = auth::agent(depot)?.clone();
    let rows: Vec<stock::CountRow> = sqlx::query_as(&format!("{} WHERE c.agent_id = $1 ORDER BY c.created_at DESC LIMIT 30", stock::COUNT_SELECT)).bind(me.agent_id).fetch_all(&state.db).await?;
    Ok(Reply::ok(rows))
}

#[derive(Deserialize)]
struct CountBody {
    counted: BTreeMap<String, i64>,
    note: Option<String>,
}

/// "This is what I hold": compared with what the ledger says they should hold.
#[handler]
async fn create_count(req: &mut Request, depot: &mut Depot) -> Res {
    let state = app(depot).clone();
    let me = auth::agent(depot)?.clone();
    let b: CountBody = req.parse_json().await?;
    let result = stock::record_count(&state.db, me.agent_id, b.counted, b.note.as_deref().unwrap_or(""), &me.name).await?;
    audit::log(&state.db, &auth::principal(depot)?.actor(), "stock_count", "agent", &me.agent_id.to_string(), result.clone()).await;
    Ok(Reply::ok(result))
}

#[handler]
async fn export_orders(depot: &mut Depot) -> Res {
    let state = app(depot).clone();
    let me = auth::agent(depot)?.clone();
    let rows: Vec<AgentOrder> = sqlx::query_as(&format!("{ORDER_SELECT} WHERE o.agent_id = $1 ORDER BY o.assigned_on DESC NULLS LAST")).bind(me.agent_id).fetch_all(&state.db).await?;
    let data = rows
        .into_iter()
        .map(|o| {
            vec![
                o.number,
                o.fullname.unwrap_or_default(),
                o.phone.unwrap_or_default(),
                o.state,
                o.address.unwrap_or_default(),
                o.item,
                exports::books_text(&o.books),
                o.order_amount.to_string(),
                o.delivery_status.clone().unwrap_or_default(),
                exports::stamp(o.assigned_on),
                exports::stamp(o.delivered_on),
                o.failed_reason.unwrap_or_default(),
                o.delivery_cost.map(|c| c.to_string()).unwrap_or_default(),
                o.amount_due.map(|c| c.to_string()).unwrap_or_default(),
                if o.delivery_status.as_deref() == Some("delivered") { o.payment_status.clone() } else { String::new() },
                exports::stamp(o.paid_on),
            ]
        })
        .collect();
    let bytes = exports::to_csv(&["Order", "Customer", "Phone", "State", "Address", "Item", "Books", "Amount", "Status", "Assigned", "Delivered", "Failed because", "Delivery pay", "To turn in", "Payment", "Paid on"], data)?;
    Ok(Reply::csv(format!("my-orders-{}.csv", exports::today()), bytes))
}

#[handler]
async fn export_ledger(depot: &mut Depot) -> Res {
    let state = app(depot).clone();
    let me = auth::agent(depot)?.clone();
    let rows: Vec<stock::EntryRow> = sqlx::query_as(&format!("{} WHERE e.agent_id = $1 ORDER BY e.created_at", stock::ENTRY_SELECT)).bind(me.agent_id).fetch_all(&state.db).await?;
    Ok(Reply::csv(format!("my-stock-{}.csv", exports::today()), exports::ledger_csv(rows, false)?))
}
