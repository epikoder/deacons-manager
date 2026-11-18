//! The money agents turn in. An agent who has delivered orders owes the office what the customers paid, less the
//! delivery pay they keep. They turn it in for several orders at once, in one payment, through Paystack (the server
//! starts the payment and confirms it itself); the office can also record payments by hand, for chosen orders or a
//! whole date range, so older orders can catch up. Every order carries its own payment status.
//!
//! An order is `unpaid` until it is in a payment; while an online payment is open it is `processing` (so it can't
//! be put in a second payment); when the money is confirmed it is `paid`. A payment never half-applies: its orders
//! change status together, in one transaction.

use std::collections::BTreeMap;

use chrono::{DateTime, NaiveDate, TimeZone, Utc};
use salvo::prelude::*;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sqlx::{FromRow, PgConnection, PgPool};
use uuid::Uuid;

use crate::{
    audit::{self, Actor},
    auth,
    auth::AgentP,
    error::{ApiError, Reply, Res},
    rules,
    state::{app, AppState},
    util::{self, paging},
};

pub mod agent;
pub mod cli;
pub mod gateway;

/// What an agent turns in for an order `o`: the amount less their delivery pay, never below zero (see `rules::amount_due`).
pub const NET: &str = "greatest(o.order_amount - greatest(coalesce(o.delivery_cost, 0), 0), 0)";

/// An online payment that has been open this long without the money arriving is checked, and let go if it never will.
const STALE_MINUTES: i64 = 30;
const MAX_ORDERS: usize = 500;

pub fn router() -> Router {
    Router::new()
        .get(list)
        .push(Router::with_path("summary").get(summary))
        .push(Router::with_path("mark").post(mark))
        .push(Router::with_path("mark-range").post(mark_range))
        .push(Router::with_path("{id}").get(show))
        .push(Router::with_path("{id}/verify").post(check))
        .push(Router::with_path("{id}/cancel").post(cancel))
}

/// The routes Paystack (not a signed-in person) calls.
pub fn public_router() -> Router {
    Router::new().push(Router::with_path("paystack/webhook").post(webhook))
}

// ── What a payment looks like ───────────────────────────────────────────────

#[derive(Serialize, FromRow, Clone)]
pub struct Remittance {
    pub id: Uuid,
    pub reference: String,
    pub agent_id: Uuid,
    pub agent_name: String,
    pub method: String,
    pub status: String,
    pub amount: i64,
    pub order_count: i32,
    pub channel: Option<String>,
    pub fee: Option<i64>,
    pub gateway_response: Option<String>,
    pub note: String,
    pub actor_kind: String,
    pub actor_name: String,
    pub created_at: DateTime<Utc>,
    pub paid_at: Option<DateTime<Utc>>,
}

pub const REMITTANCE_SELECT: &str = "SELECT r.id, r.reference, r.agent_id, a.fullname AS agent_name, r.method, r.status, r.amount, r.order_count, r.channel, r.fee, r.gateway_response, r.note,
    r.actor_kind, r.actor_name, r.created_at, r.paid_at FROM payments.remittance r JOIN public.agents a ON a.id = r.agent_id";

#[derive(Serialize, FromRow)]
pub struct PaidOrder {
    pub id: Uuid,
    pub number: String,
    pub source: String,
    pub fullname: Option<String>,
    pub state: String,
    pub order_amount: i32,
    pub delivery_cost: i32,
    pub amount: i32,
    pub delivered_on: Option<DateTime<Utc>>,
    pub payment_status: String,
}

pub async fn orders_of(db: &PgPool, remittance: Uuid) -> Result<Vec<PaidOrder>, ApiError> {
    Ok(sqlx::query_as(
        "SELECT o._id AS id, o.id AS number, o.source, o.fullname, o.state, ro.order_amount, ro.delivery_cost, ro.amount, o.delivered_on, o.payment_status
         FROM payments.remittance_order ro JOIN public.orders o ON o._id = ro.order_id WHERE ro.remittance_id = $1 ORDER BY o.delivered_on NULLS LAST, o.id",
    )
    .bind(remittance)
    .fetch_all(db)
    .await?)
}

pub async fn fetch(db: &PgPool, id: Uuid) -> Result<Remittance, ApiError> {
    sqlx::query_as(&format!("{REMITTANCE_SELECT} WHERE r.id = $1")).bind(id).fetch_optional(db).await?.ok_or_else(|| ApiError::not_found("that payment doesn't exist"))
}

fn reference(prefix: &str) -> String {
    format!("{prefix}-{}", util::random_token(12))
}

/// Noon in Lagos on `day`: a date picked by the office, kept clear of any day boundary in whatever zone it's viewed in.
fn at_noon_lagos(day: NaiveDate) -> DateTime<Utc> {
    chrono::FixedOffset::east_opt(3600).unwrap().from_local_datetime(&day.and_hms_opt(12, 0, 0).unwrap()).unwrap().with_timezone(&Utc)
}

// ── Starting an online payment ──────────────────────────────────────────────

#[derive(Serialize)]
pub struct Started {
    pub id: Uuid,
    pub reference: String,
    pub access_code: String,
    pub public_key: String,
    pub amount: i64,
    pub order_count: i32,
    pub email: String,
}

#[derive(FromRow)]
struct Lock {
    agent_id: Option<Uuid>,
    delivery_status: Option<String>,
    archived: bool,
    payment_status: String,
    /// Whether the office has set the agent's delivery pay (it sets what the agent keeps, so what they owe).
    pay_set: bool,
    due: i64,
}

/// Opens one online payment for several of an agent's delivered orders. The orders become `processing` at once, so
/// they can't be in a second payment, and are released again if the payment fails or is cancelled.
pub async fn start_online(state: &AppState, agent: &AgentP, ids: Vec<Uuid>, actor: &Actor) -> Result<Started, ApiError> {
    if !state.cfg.paystack.enabled() {
        return Err(ApiError::unavailable("paying online isn't set up yet. Ask the office to record your payment"));
    }
    let mut ids = ids;
    ids.sort();
    ids.dedup();
    if ids.is_empty() {
        return Err(ApiError::bad("choose the orders you are paying for"));
    }
    if ids.len() > MAX_ORDERS {
        return Err(ApiError::bad(format!("pay for at most {MAX_ORDERS} orders at a time")));
    }
    let mut tx = state.db.begin().await?;
    let rows: Vec<Lock> = sqlx::query_as(&format!(
        "SELECT o.agent_id, o.delivery_status, (o.archived_on IS NOT NULL) AS archived, o.payment_status, (o.delivery_cost IS NOT NULL) AS pay_set, {NET}::bigint AS due FROM public.orders o WHERE o._id = ANY($1) FOR UPDATE"
    ))
    .bind(&ids)
    .fetch_all(&mut *tx)
    .await?;
    if rows.len() != ids.len() || rows.iter().any(|r| r.agent_id != Some(agent.agent_id)) {
        return Err(ApiError::not_found("some of those orders aren't yours"));
    }
    if rows.iter().any(|r| r.delivery_status.as_deref() != Some("delivered") || r.archived) {
        return Err(ApiError::bad("only delivered orders can be paid for"));
    }
    // What an agent owes depends on the delivery pay they keep, so it has to be set before they can pay online.
    if rows.iter().any(|r| !r.pay_set) {
        return Err(ApiError::bad("the office hasn't set your delivery pay on some of these orders yet. Leave them out for now, or ask the office to set it"));
    }
    if rows.iter().any(|r| r.payment_status == "processing") {
        return Err(ApiError::conflict("some of these orders are already in a payment you started. Finish or cancel that one first"));
    }
    if rows.iter().any(|r| r.payment_status == "paid") {
        return Err(ApiError::conflict("some of these orders are already paid for"));
    }
    let total: i64 = rows.iter().map(|r| r.due).sum();
    if total < rules::MIN_ONLINE_PAYMENT {
        return Err(ApiError::bad(format!("the total is ₦{total}. An online payment needs at least ₦{}", rules::MIN_ONLINE_PAYMENT)));
    }
    let reference = reference("DCN");
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO payments.remittance (reference, agent_id, method, status, amount, order_count, email, actor_kind, actor_id, actor_name) VALUES ($1, $2, 'paystack', 'pending', $3, $4, $5, $6, $7, $8) RETURNING id",
    )
    .bind(&reference)
    .bind(agent.agent_id)
    .bind(total)
    .bind(ids.len() as i32)
    .bind(&agent.email)
    .bind(actor.kind)
    .bind(&actor.id)
    .bind(&actor.name)
    .fetch_one(&mut *tx)
    .await?;
    sqlx::query(&format!(
        "INSERT INTO payments.remittance_order (remittance_id, order_id, order_amount, delivery_cost, amount)
         SELECT $1, o._id, o.order_amount, greatest(coalesce(o.delivery_cost, 0), 0), {NET} FROM public.orders o WHERE o._id = ANY($2)"
    ))
    .bind(id)
    .bind(&ids)
    .execute(&mut *tx)
    .await?;
    sqlx::query("UPDATE public.orders SET payment_status = 'processing', payment_id = $1, updated_at = now() WHERE _id = ANY($2)").bind(id).bind(&ids).execute(&mut *tx).await?;
    tx.commit().await?;

    let metadata = json!({ "remittance_id": id, "agent": agent.name, "orders": ids.len(), "custom_fields": [
        { "display_name": "Agent", "variable_name": "agent", "value": agent.name },
        { "display_name": "Orders", "variable_name": "orders", "value": ids.len() } ] });
    match gateway::initialize(state, &agent.email, total * 100, &reference, metadata).await {
        Ok(init) => {
            sqlx::query("UPDATE payments.remittance SET access_code = $2, updated_at = now() WHERE id = $1").bind(id).bind(&init.access_code).execute(&state.db).await?;
            Ok(Started { id, reference, access_code: init.access_code, public_key: state.cfg.paystack.public_key.clone(), amount: total, order_count: ids.len() as i32, email: agent.email.clone() })
        }
        Err(e) => {
            let mut c = state.db.acquire().await?;
            release(&mut c, id, "failed", "The payment couldn't be started").await?;
            Err(e)
        }
    }
}

/// Lets an open payment go: its orders are unpaid again and the payment is marked `status`.
async fn release(conn: &mut PgConnection, id: Uuid, status: &str, why: &str) -> Result<(), ApiError> {
    sqlx::query("UPDATE payments.remittance SET status = $2, gateway_response = coalesce(nullif($3, ''), gateway_response), updated_at = now() WHERE id = $1 AND status = 'pending'")
        .bind(id)
        .bind(status)
        .bind(why)
        .execute(&mut *conn)
        .await?;
    sqlx::query("UPDATE public.orders SET payment_status = 'unpaid', payment_id = NULL, updated_at = now() WHERE payment_id = $1 AND payment_status = 'processing'").bind(id).execute(conn).await?;
    Ok(())
}

// ── Confirming what Paystack says ───────────────────────────────────────────

#[derive(FromRow)]
struct Open {
    reference: String,
    status: String,
    method: String,
    amount: i64,
    order_count: i32,
    age_minutes: i64,
}

/// Asks Paystack what became of a payment and acts on the answer: money that arrived settles its orders; a payment
/// that failed lets them go. A payment merely sitting open is left alone unless `cancel` (the person gave up on it)
/// or it has been open past `STALE_MINUTES`. Safe to call any number of times, from any number of places.
pub async fn settle(state: &AppState, id: Uuid, give_up: bool) -> Result<Remittance, ApiError> {
    let cur: Open = sqlx::query_as("SELECT reference, status, method, amount, order_count, (extract(epoch FROM now() - created_at) / 60)::bigint AS age_minutes FROM payments.remittance WHERE id = $1")
        .bind(id)
        .fetch_optional(&state.db)
        .await?
        .ok_or_else(|| ApiError::not_found("that payment doesn't exist"))?;
    if cur.method != "paystack" || cur.status == "success" || !state.cfg.paystack.enabled() {
        return fetch(&state.db, id).await;
    }
    let seen = gateway::verify(state, &cur.reference).await?;
    match seen {
        Some(v) if v.status == "success" => {
            if v.amount_kobo != cur.amount * 100 || v.currency != "NGN" {
                // Money came, but not the amount we asked for: nothing is applied, and a person has to look.
                tracing::error!(reference = %cur.reference, expected = cur.amount * 100, paid = v.amount_kobo, currency = %v.currency, "a payment came in for the wrong amount");
                let mut c = state.db.acquire().await?;
                release(&mut c, id, "failed", &format!("Paystack took {} {} but ₦{} was expected", v.amount_kobo / 100, v.currency, cur.amount)).await?;
                audit::log(&state.db, &Actor::system("paystack"), "payment_amount_mismatch", "payment", &id.to_string(), json!({ "expected_kobo": cur.amount * 100, "paid_kobo": v.amount_kobo, "currency": v.currency })).await;
            } else {
                let applied = finalize(&state.db, id, &v).await?;
                if applied {
                    audit::log(&state.db, &Actor::system("paystack"), "payment_received", "payment", &id.to_string(), json!({ "reference": cur.reference, "amount": cur.amount, "orders": cur.order_count })).await;
                }
            }
        }
        Some(v) if matches!(v.status.as_str(), "failed" | "reversed") => {
            let mut c = state.db.acquire().await?;
            release(&mut c, id, "failed", if v.gateway_response.is_empty() { "The payment failed" } else { &v.gateway_response }).await?;
        }
        Some(v) if give_up && matches!(v.status.as_str(), "pending" | "ongoing" | "processing" | "queued") => {
            return Err(ApiError::conflict("Paystack is still working on this payment. Check again in a minute"));
        }
        other => {
            // Never paid (abandoned), or Paystack never heard of it.
            if cur.status == "pending" && (give_up || cur.age_minutes >= STALE_MINUTES) {
                let in_flight = matches!(&other, Some(v) if matches!(v.status.as_str(), "pending" | "ongoing" | "processing" | "queued"));
                if !in_flight {
                    let mut c = state.db.acquire().await?;
                    release(&mut c, id, "abandoned", "Not completed").await?;
                }
            }
        }
    }
    fetch(&state.db, id).await
}

/// Records the money and marks the payment's orders paid, together. Returns whether this call did it (a second
/// confirmation of the same payment does nothing).
async fn finalize(db: &PgPool, id: Uuid, v: &gateway::Verified) -> Result<bool, ApiError> {
    let mut tx = db.begin().await?;
    let status: String = sqlx::query_scalar("SELECT status FROM payments.remittance WHERE id = $1 FOR UPDATE").bind(id).fetch_one(&mut *tx).await?;
    if status == "success" {
        return Ok(false);
    }
    let paid_at = v.paid_at.unwrap_or_else(Utc::now);
    sqlx::query(
        "UPDATE payments.remittance SET status = 'success', paid_at = $2, channel = $3, fee = $4, paystack_id = $5, gateway_response = $6, updated_at = now() WHERE id = $1",
    )
    .bind(id)
    .bind(paid_at)
    .bind(&v.channel)
    .bind(v.fees_kobo)
    .bind(v.id)
    .bind(&v.gateway_response)
    .execute(&mut *tx)
    .await?;
    // Orders still in this payment, or let go of since (a late confirmation); not ones another payment has taken.
    let n = sqlx::query(
        "UPDATE public.orders SET payment_status = 'paid', paid_on = $2, payment_id = $1, updated_at = now()
         WHERE _id IN (SELECT order_id FROM payments.remittance_order WHERE remittance_id = $1) AND delivery_status = 'delivered' AND (payment_id = $1 OR payment_status = 'unpaid')",
    )
    .bind(id)
    .bind(paid_at)
    .execute(&mut *tx)
    .await?
    .rows_affected();
    let expected: i32 = sqlx::query_scalar("SELECT order_count FROM payments.remittance WHERE id = $1").bind(id).fetch_one(&mut *tx).await?;
    tx.commit().await?;
    if n as i32 != expected {
        tracing::error!(payment = %id, applied = n, expected, "a payment was received but not every order in it could be marked paid");
        audit::log(db, &Actor::system("paystack"), "payment_partly_applied", "payment", &id.to_string(), json!({ "applied": n, "expected": expected })).await;
    }
    Ok(true)
}

/// Looks again, in the background, at online payments that have been open a while (see `reconcile`), without
/// making whoever asked for a page wait on Paystack.
pub fn reconcile_soon(state: &AppState, agent: Option<Uuid>) {
    // One pass at a time: a page that refreshes every few seconds must not pile up calls to Paystack.
    static RUNNING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if state.cfg.paystack.enabled() && RUNNING.compare_exchange(false, true, std::sync::atomic::Ordering::AcqRel, std::sync::atomic::Ordering::Acquire).is_ok() {
        let state = state.clone();
        tokio::spawn(async move {
            reconcile(&state, agent).await;
            RUNNING.store(false, std::sync::atomic::Ordering::Release);
        });
    }
}

/// Looks again at online payments that have been open a while, so orders stuck "processing" are settled or freed
/// even if nobody comes back to the page and the webhook never arrived.
pub async fn reconcile(state: &AppState, agent: Option<Uuid>) {
    if !state.cfg.paystack.enabled() {
        return;
    }
    let ids: Result<Vec<Uuid>, _> = sqlx::query_scalar(
        "SELECT id FROM payments.remittance WHERE method = 'paystack' AND status = 'pending' AND created_at < now() - make_interval(mins => $1) AND ($2::uuid IS NULL OR agent_id = $2) ORDER BY created_at LIMIT 20",
    )
    .bind(STALE_MINUTES as i32)
    .bind(agent)
    .fetch_all(&state.db)
    .await;
    for id in ids.unwrap_or_default() {
        if let Err(e) = settle(state, id, false).await {
            tracing::warn!(payment = %id, error = %e, "couldn't settle an open payment");
        }
    }
}

/// Background job: every few minutes, settle online payments left open.
pub async fn run(state: AppState) {
    tracing::info!("settling open online payments");
    loop {
        reconcile(&state, None).await;
        tokio::time::sleep(std::time::Duration::from_secs(300)).await;
    }
}

/// Paystack's own call to say a payment happened. Only a request signed with our secret key is believed, and even
/// then the payment is checked with Paystack before anything changes.
#[handler]
async fn webhook(req: &mut Request, depot: &mut Depot) -> Res {
    let state = app(depot).clone();
    if !state.cfg.paystack.enabled() {
        return Err(ApiError::unavailable("not set up"));
    }
    let sig = req.headers().get("x-paystack-signature").and_then(|v| v.to_str().ok()).unwrap_or_default().to_string();
    let body = req.payload().await.map_err(|_| ApiError::bad("unreadable"))?.to_vec();
    if !gateway::signature_ok(&state.cfg.paystack.secret_key, &body, &sig) {
        return Err(ApiError::unauthorized("bad signature"));
    }
    let event: Value = serde_json::from_slice(&body).map_err(|_| ApiError::bad("not json"))?;
    if event["event"] == "charge.success" {
        if let Some(r) = event["data"]["reference"].as_str() {
            let id: Option<Uuid> = sqlx::query_scalar("SELECT id FROM payments.remittance WHERE reference = $1").bind(r).fetch_optional(&state.db).await?;
            if let Some(id) = id {
                // A failure here is answered with an error so Paystack sends it again.
                settle(&state, id, false).await?;
            }
        }
    }
    Ok(Reply::done())
}

// ── Recording payments by hand ──────────────────────────────────────────────

#[derive(Serialize, Default)]
pub struct Skipped {
    pub id: Uuid,
    pub number: String,
    pub reason: String,
}

#[derive(Serialize, Default)]
pub struct Marked {
    pub marked: i64,
    pub amount: i64,
    pub agents: i64,
    pub skipped: Vec<Skipped>,
}

#[derive(FromRow)]
struct MarkRow {
    id: Uuid,
    number: String,
    agent_id: Option<Uuid>,
    delivery_status: Option<String>,
    archived: bool,
    payment_status: String,
    method: Option<String>,
    due: i64,
}

async fn lock_for_marking(conn: &mut PgConnection, ids: &[Uuid]) -> Result<Vec<MarkRow>, ApiError> {
    Ok(sqlx::query_as(&format!(
        "SELECT o._id AS id, o.id AS number, o.agent_id, o.delivery_status, (o.archived_on IS NOT NULL) AS archived, o.payment_status, r.method, {NET}::bigint AS due
         FROM public.orders o LEFT JOIN payments.remittance r ON r.id = o.payment_id WHERE o._id = ANY($1) ORDER BY o.delivered_on NULLS LAST, o.id FOR UPDATE OF o"
    ))
    .bind(ids)
    .fetch_all(conn)
    .await?)
}

/// Records that these orders' money has been turned in. One payment is written per agent (a payment is always one
/// agent's). `backfill` is for orders that were settled before this system tracked it: they are dated when they were
/// delivered, so past months read as paid. Orders that can't be marked are skipped and said so, never failed on.
pub async fn mark_paid(conn: &mut PgConnection, ids: &[Uuid], paid_on: Option<NaiveDate>, backfill: bool, note: &str, actor: &Actor) -> Result<Marked, ApiError> {
    let rows = lock_for_marking(conn, ids).await?;
    let mut out = Marked::default();
    let mut by_agent: BTreeMap<Uuid, Vec<&MarkRow>> = BTreeMap::new();
    for r in &rows {
        let why = if r.delivery_status.as_deref() != Some("delivered") || r.archived {
            Some("it isn't a delivered order")
        } else if r.agent_id.is_none() {
            Some("it has no agent")
        } else if r.payment_status == "paid" {
            Some("it is already paid")
        } else if r.payment_status == "processing" {
            Some("a payment for it is in progress")
        } else {
            None
        };
        match (why, r.agent_id) {
            (Some(w), _) => out.skipped.push(Skipped { id: r.id, number: r.number.clone(), reason: w.into() }),
            (None, Some(a)) => by_agent.entry(a).or_default().push(r),
            _ => {}
        }
    }
    let when = paid_on.map(at_noon_lagos);
    for (agent, orders) in by_agent {
        let order_ids: Vec<Uuid> = orders.iter().map(|o| o.id).collect();
        let total: i64 = orders.iter().map(|o| o.due).sum();
        let rid: Uuid = sqlx::query_scalar(
            "INSERT INTO payments.remittance (reference, agent_id, method, status, amount, order_count, note, actor_kind, actor_id, actor_name, paid_at)
             VALUES ($1, $2, $3, 'success', $4, $5, $6, $7, $8, $9, coalesce($10, now())) RETURNING id",
        )
        .bind(reference(if backfill { "BKF" } else { "MAN" }))
        .bind(agent)
        .bind(if backfill { "backfill" } else { "manual" })
        .bind(total)
        .bind(order_ids.len() as i32)
        .bind(note)
        .bind(actor.kind)
        .bind(&actor.id)
        .bind(&actor.name)
        .bind(when)
        .fetch_one(&mut *conn)
        .await?;
        sqlx::query(&format!(
            "INSERT INTO payments.remittance_order (remittance_id, order_id, order_amount, delivery_cost, amount)
             SELECT $1, o._id, o.order_amount, greatest(coalesce(o.delivery_cost, 0), 0), {NET} FROM public.orders o WHERE o._id = ANY($2)"
        ))
        .bind(rid)
        .bind(&order_ids)
        .execute(&mut *conn)
        .await?;
        sqlx::query("UPDATE public.orders SET payment_status = 'paid', paid_on = CASE WHEN $3 THEN coalesce(delivered_on, now()) ELSE coalesce($4, now()) END, payment_id = $2, updated_at = now() WHERE _id = ANY($1)")
            .bind(&order_ids)
            .bind(rid)
            .bind(backfill)
            .bind(when)
            .execute(&mut *conn)
            .await?;
        out.marked += order_ids.len() as i64;
        out.amount += total;
        out.agents += 1;
    }
    Ok(out)
}

/// Takes orders back to unpaid, for a payment recorded wrongly. Money that really came through Paystack isn't undone
/// here (a refund is a matter for Paystack), and an order with a payment in progress is left to finish or be cancelled.
pub async fn mark_unpaid(conn: &mut PgConnection, ids: &[Uuid]) -> Result<Marked, ApiError> {
    let rows = lock_for_marking(conn, ids).await?;
    let mut out = Marked::default();
    let mut ok: Vec<Uuid> = Vec::new();
    for r in &rows {
        let why = match (r.payment_status.as_str(), r.method.as_deref()) {
            ("unpaid", _) => Some("it isn't marked paid"),
            ("processing", _) => Some("a payment for it is in progress"),
            ("paid", Some("paystack")) => Some("it was paid online, and that can't be undone here"),
            _ => None,
        };
        match why {
            Some(w) => out.skipped.push(Skipped { id: r.id, number: r.number.clone(), reason: w.into() }),
            None => {
                out.amount += r.due;
                ok.push(r.id);
            }
        }
    }
    if ok.is_empty() {
        return Ok(out);
    }
    let affected: Vec<Uuid> = sqlx::query_scalar("SELECT DISTINCT payment_id FROM public.orders WHERE _id = ANY($1) AND payment_id IS NOT NULL").bind(&ok).fetch_all(&mut *conn).await?;
    sqlx::query("DELETE FROM payments.remittance_order ro USING public.orders o WHERE o._id = ro.order_id AND o.payment_id = ro.remittance_id AND o._id = ANY($1)").bind(&ok).execute(&mut *conn).await?;
    sqlx::query("UPDATE public.orders SET payment_status = 'unpaid', paid_on = NULL, payment_id = NULL, updated_at = now() WHERE _id = ANY($1)").bind(&ok).execute(&mut *conn).await?;
    sqlx::query(
        "UPDATE payments.remittance r SET amount = coalesce((SELECT sum(amount) FROM payments.remittance_order WHERE remittance_id = r.id), 0),
            order_count = (SELECT count(*) FROM payments.remittance_order WHERE remittance_id = r.id), updated_at = now() WHERE r.id = ANY($1)",
    )
    .bind(&affected)
    .execute(&mut *conn)
    .await?;
    sqlx::query("DELETE FROM payments.remittance WHERE id = ANY($1) AND order_count = 0").bind(&affected).execute(&mut *conn).await?;
    out.marked = ok.len() as i64;
    Ok(out)
}

/// The delivered orders delivered on or between two days (Lagos days), optionally one agent's.
pub async fn orders_between(conn: &mut PgConnection, from: NaiveDate, to: NaiveDate, agent: Option<Uuid>) -> Result<Vec<Uuid>, ApiError> {
    Ok(sqlx::query_scalar(
        "SELECT o._id FROM public.orders o WHERE o.delivery_status = 'delivered' AND o.archived_on IS NULL AND o.agent_id IS NOT NULL AND ($3::uuid IS NULL OR o.agent_id = $3)
           AND (coalesce(o.delivered_on, o.created_at) AT TIME ZONE 'Africa/Lagos')::date BETWEEN $1 AND $2",
    )
    .bind(from)
    .bind(to)
    .bind(agent)
    .fetch_all(conn)
    .await?)
}

fn check_day(day: NaiveDate, what: &str) -> Result<(), ApiError> {
    let lagos_today = Utc::now().with_timezone(&chrono::FixedOffset::east_opt(3600).unwrap()).date_naive();
    if day > lagos_today || day < NaiveDate::from_ymd_opt(2020, 1, 1).unwrap() {
        return Err(ApiError::bad(format!("{what} can't be in the future, or before 2020")));
    }
    Ok(())
}

fn status_of(s: &str) -> Result<bool, ApiError> {
    match s {
        "paid" => Ok(true),
        "unpaid" => Ok(false),
        _ => Err(ApiError::bad("the status is paid or unpaid")),
    }
}

#[derive(Deserialize)]
struct MarkBody {
    order_ids: Vec<Uuid>,
    status: String,
    paid_on: Option<NaiveDate>,
    note: Option<String>,
}

fn clean_note(n: Option<String>) -> Result<String, ApiError> {
    let n = n.unwrap_or_default().trim().to_string();
    if n.chars().count() > 300 {
        return Err(ApiError::bad("keep the note under 300 characters"));
    }
    Ok(n)
}

#[handler]
async fn mark(req: &mut Request, depot: &mut Depot) -> Res {
    let state = app(depot).clone();
    let b: MarkBody = req.parse_json().await?;
    let paid = status_of(&b.status)?;
    let mut ids = b.order_ids;
    ids.sort();
    ids.dedup();
    if ids.is_empty() {
        return Err(ApiError::bad("choose the orders to update"));
    }
    if ids.len() > 5000 {
        return Err(ApiError::bad("update at most 5,000 orders at a time; use a date range for more"));
    }
    if let Some(d) = b.paid_on {
        check_day(d, "the payment date")?;
    }
    let note = clean_note(b.note)?;
    let who = auth::principal(depot)?.actor();
    let mut tx = state.db.begin().await?;
    let out = if paid { mark_paid(&mut tx, &ids, b.paid_on, false, &note, &who).await? } else { mark_unpaid(&mut tx, &ids).await? };
    tx.commit().await?;
    audit::log(&state.db, &who, if paid { "mark_orders_paid" } else { "mark_orders_unpaid" }, "payment", "", json!({ "orders": out.marked, "amount": out.amount, "skipped": out.skipped.len() })).await;
    Ok(Reply::ok(out))
}

#[derive(Deserialize)]
struct RangeBody {
    from: NaiveDate,
    to: NaiveDate,
    agent_id: Option<Uuid>,
    status: String,
    paid_on: Option<NaiveDate>,
    note: Option<String>,
    /// Work out what would change, and change nothing.
    preview: Option<bool>,
}

/// Marks every delivered order in a range of delivery days (optionally one agent's) paid or unpaid. With `preview`
/// the same work is done and then undone, so what is shown is exactly what would happen.
#[handler]
async fn mark_range(req: &mut Request, depot: &mut Depot) -> Res {
    let state = app(depot).clone();
    let b: RangeBody = req.parse_json().await?;
    let paid = status_of(&b.status)?;
    if b.from > b.to {
        return Err(ApiError::bad("the start of the range is after its end"));
    }
    if (b.to - b.from).num_days() > 366 * 6 {
        return Err(ApiError::bad("choose a range of at most six years"));
    }
    if let Some(d) = b.paid_on {
        check_day(d, "the payment date")?;
    }
    let note = clean_note(b.note)?;
    let who = auth::principal(depot)?.actor();
    let mut tx = state.db.begin().await?;
    let ids = orders_between(&mut tx, b.from, b.to, b.agent_id).await?;
    let out = if paid { mark_paid(&mut tx, &ids, b.paid_on, false, &note, &who).await? } else { mark_unpaid(&mut tx, &ids).await? };
    if b.preview.unwrap_or(false) {
        tx.rollback().await?;
        return Ok(Reply::ok(json!({ "preview": true, "in_range": ids.len(), "result": out })));
    }
    tx.commit().await?;
    audit::log(&state.db, &who, if paid { "mark_range_paid" } else { "mark_range_unpaid" }, "payment", "", json!({ "from": b.from, "to": b.to, "agent": b.agent_id, "orders": out.marked, "amount": out.amount })).await;
    Ok(Reply::ok(json!({ "preview": false, "in_range": ids.len(), "result": out })))
}

// ── Office views ────────────────────────────────────────────────────────────

fn payment_id(req: &Request) -> Result<Uuid, ApiError> {
    req.param::<String>("id").and_then(|s| Uuid::parse_str(&s).ok()).ok_or_else(|| ApiError::bad("that isn't a valid payment id"))
}

#[handler]
async fn list(req: &mut Request, depot: &mut Depot) -> Res {
    let state = app(depot).clone();
    let (page, per, offset) = paging(req.query("page"), req.query("per_page"));
    let s = |k: &str| req.query::<String>(k).unwrap_or_default().trim().to_string();
    let (q, status, method) = (s("q"), s("status"), s("method"));
    let agent: Option<Uuid> = req.query::<String>("agent_id").and_then(|v| Uuid::parse_str(&v).ok());
    let from: Option<NaiveDate> = req.query::<String>("from").and_then(|v| v.parse().ok());
    let to: Option<NaiveDate> = req.query::<String>("to").and_then(|v| v.parse().ok());
    let filter = " WHERE ($1 = '' OR r.reference ILIKE '%' || $1 || '%' OR a.fullname ILIKE '%' || $1 || '%') AND ($2 = '' OR r.status = $2) AND ($3 = '' OR r.method = $3) AND ($4::uuid IS NULL OR r.agent_id = $4)
        AND ($5::date IS NULL OR (r.created_at AT TIME ZONE 'Africa/Lagos')::date >= $5) AND ($6::date IS NULL OR (r.created_at AT TIME ZONE 'Africa/Lagos')::date <= $6)";
    let (total,): (i64,) = sqlx::query_as(&format!("SELECT count(*) FROM payments.remittance r JOIN public.agents a ON a.id = r.agent_id{filter}")).bind(&q).bind(&status).bind(&method).bind(agent).bind(from).bind(to).fetch_one(&state.db).await?;
    let rows: Vec<Remittance> = sqlx::query_as(&format!("{REMITTANCE_SELECT}{filter} ORDER BY r.created_at DESC, r.id LIMIT {per} OFFSET {offset}")).bind(&q).bind(&status).bind(&method).bind(agent).bind(from).bind(to).fetch_all(&state.db).await?;
    Ok(Reply::ok(json!({ "rows": rows, "total": total, "page": page, "per_page": per })))
}

#[handler]
async fn show(req: &mut Request, depot: &mut Depot) -> Res {
    let state = app(depot).clone();
    let id = payment_id(req)?;
    Ok(Reply::ok(json!({ "payment": fetch(&state.db, id).await?, "orders": orders_of(&state.db, id).await? })))
}

/// Checks an online payment with Paystack now.
#[handler]
async fn check(req: &mut Request, depot: &mut Depot) -> Res {
    let state = app(depot).clone();
    let id = payment_id(req)?;
    let p = settle(&state, id, false).await?;
    Ok(Reply::ok(json!({ "payment": p, "orders": orders_of(&state.db, id).await? })))
}

/// Lets go of an online payment that was never completed (its orders become unpaid again).
#[handler]
async fn cancel(req: &mut Request, depot: &mut Depot) -> Res {
    let state = app(depot).clone();
    let id = payment_id(req)?;
    let p = settle(&state, id, true).await?;
    audit::log(&state.db, &auth::principal(depot)?.actor(), "cancel_payment", "payment", &id.to_string(), json!({ "status": p.status })).await;
    Ok(Reply::ok(json!({ "payment": p, "orders": orders_of(&state.db, id).await? })))
}

async fn rows(db: &PgPool, sql: &str, year: i32) -> Result<Value, sqlx::Error> {
    sqlx::query_scalar(&format!("SELECT coalesce(json_agg(t), '[]'::json)::jsonb FROM ({sql}) t")).bind(year).fetch_one(db).await
}

/// Where the money stands, for the office: what agents owe, what came in, and how it is moving.
#[handler]
async fn summary(req: &mut Request, depot: &mut Depot) -> Res {
    let state = app(depot).clone();
    reconcile_soon(&state, None);
    let db = &state.db;
    let this_year: i32 = sqlx::query_scalar("SELECT extract(year FROM now() AT TIME ZONE 'Africa/Lagos')::int").fetch_one(db).await?;
    let year = req.query::<i32>("year").filter(|y| (2020..=2100).contains(y)).unwrap_or(this_year);
    let joined = "FROM public.orders o JOIN payments.remittance_order ro ON ro.remittance_id = o.payment_id AND ro.order_id = o._id JOIN payments.remittance r ON r.id = o.payment_id WHERE o.payment_status = 'paid'";

    let owed: Value = sqlx::query_scalar(&format!(
        "SELECT row_to_json(t)::jsonb FROM (SELECT
            count(*) FILTER (WHERE o.payment_status = 'unpaid') AS owed_orders,
            coalesce(sum({NET}) FILTER (WHERE o.payment_status = 'unpaid'), 0)::bigint AS owed,
            count(*) FILTER (WHERE o.payment_status = 'processing') AS processing_orders,
            coalesce(sum({NET}) FILTER (WHERE o.payment_status = 'processing'), 0)::bigint AS processing,
            min(coalesce(o.delivered_on, o.created_at)) FILTER (WHERE o.payment_status = 'unpaid') AS oldest_unpaid
          FROM public.orders o WHERE o.delivery_status = 'delivered' AND o.archived_on IS NULL AND o.agent_id IS NOT NULL) t"
    ))
    .fetch_one(db)
    .await?;
    let paid: Value = sqlx::query_scalar(&format!(
        "SELECT row_to_json(t)::jsonb FROM (SELECT coalesce(sum(ro.amount), 0)::bigint AS paid, count(*) AS paid_orders,
            coalesce(sum(ro.amount) FILTER (WHERE date_trunc('month', o.paid_on AT TIME ZONE 'Africa/Lagos') = date_trunc('month', now() AT TIME ZONE 'Africa/Lagos')), 0)::bigint AS paid_month,
            coalesce(sum(ro.amount) FILTER (WHERE (o.paid_on AT TIME ZONE 'Africa/Lagos')::date = (now() AT TIME ZONE 'Africa/Lagos')::date), 0)::bigint AS paid_today
          {joined} AND extract(year FROM o.paid_on AT TIME ZONE 'Africa/Lagos')::int = $1) t"
    ))
    .bind(year)
    .fetch_one(db)
    .await?;
    let methods = rows(db, &format!("SELECT r.method, coalesce(sum(ro.amount), 0)::bigint AS amount, count(*) AS orders {joined} AND extract(year FROM o.paid_on AT TIME ZONE 'Africa/Lagos')::int = $1 GROUP BY r.method ORDER BY 2 DESC"), year).await?;
    let months = rows(
        db,
        &format!(
            "WITH d AS (SELECT date_trunc('month', coalesce(o.delivered_on, o.created_at) AT TIME ZONE 'Africa/Lagos') AS m, sum({NET}) AS v FROM public.orders o
                         WHERE o.delivery_status = 'delivered' AND o.archived_on IS NULL AND extract(year FROM coalesce(o.delivered_on, o.created_at) AT TIME ZONE 'Africa/Lagos')::int = $1 GROUP BY 1),
                  p AS (SELECT date_trunc('month', o.paid_on AT TIME ZONE 'Africa/Lagos') AS m, sum(ro.amount) AS v {joined} AND extract(year FROM o.paid_on AT TIME ZONE 'Africa/Lagos')::int = $1 GROUP BY 1)
             SELECT to_char(g, 'YYYY-MM') AS month, coalesce(d.v, 0)::bigint AS due, coalesce(p.v, 0)::bigint AS paid
             FROM generate_series(make_timestamp($1, 1, 1, 0, 0, 0), make_timestamp($1, 12, 1, 0, 0, 0), '1 month') g LEFT JOIN d ON d.m = g LEFT JOIN p ON p.m = g ORDER BY g"
        ),
        year,
    )
    .await?;
    let daily = rows(
        db,
        &format!(
            "WITH p AS (SELECT (o.paid_on AT TIME ZONE 'Africa/Lagos')::date AS d, sum(ro.amount) AS v {joined} AND o.paid_on >= now() - interval '40 days' AND $1::int > 0 GROUP BY 1)
             SELECT to_char(g, 'YYYY-MM-DD') AS day, coalesce(p.v, 0)::bigint AS paid
             FROM generate_series(((now() AT TIME ZONE 'Africa/Lagos')::date - 29)::timestamp, (now() AT TIME ZONE 'Africa/Lagos')::date::timestamp, '1 day') g LEFT JOIN p ON p.d = g::date ORDER BY g"
        ),
        year,
    )
    .await?;
    let agents = rows(
        db,
        &format!(
            "SELECT a.id, a.fullname AS name, a.state,
                count(o._id) FILTER (WHERE o.payment_status = 'unpaid') AS owed_orders,
                coalesce(sum({NET}) FILTER (WHERE o.payment_status = 'unpaid'), 0)::bigint AS owed,
                coalesce(sum({NET}) FILTER (WHERE o.payment_status = 'processing'), 0)::bigint AS processing,
                coalesce(sum(ro.amount) FILTER (WHERE o.payment_status = 'paid'), 0)::bigint AS paid,
                min(coalesce(o.delivered_on, o.created_at)) FILTER (WHERE o.payment_status = 'unpaid') AS oldest_unpaid,
                max(o.paid_on) AS last_paid_on, $1::int AS year
             FROM public.agents a
             LEFT JOIN public.orders o ON o.agent_id = a.id AND o.delivery_status = 'delivered' AND o.archived_on IS NULL
             LEFT JOIN payments.remittance_order ro ON ro.remittance_id = o.payment_id AND ro.order_id = o._id
             GROUP BY a.id HAVING count(o._id) > 0 ORDER BY 5 DESC, lower(a.fullname)"
        ),
        year,
    )
    .await?;
    let recent: Vec<Remittance> = sqlx::query_as(&format!("{REMITTANCE_SELECT} WHERE r.status IN ('success', 'pending') ORDER BY r.created_at DESC LIMIT 8")).fetch_all(db).await?;
    let years: Vec<i32> = sqlx::query_scalar("SELECT DISTINCT extract(year FROM coalesce(delivered_on, created_at) AT TIME ZONE 'Africa/Lagos')::int FROM public.orders WHERE delivery_status = 'delivered' ORDER BY 1 DESC").fetch_all(db).await?;
    Ok(Reply::ok(json!({ "year": year, "years": years, "owed": owed, "paid": paid, "methods": methods, "months": months, "daily": daily, "agents": agents, "recent": recent, "online": state.cfg.paystack.enabled() })))
}

/// One agent's money, for their own screens and the office's view of them.
#[derive(Serialize, FromRow)]
pub struct AgentMoney {
    pub owed: i64,
    pub owed_orders: i64,
    pub processing: i64,
    pub processing_orders: i64,
    pub paid: i64,
    pub paid_orders: i64,
    pub last_paid_on: Option<DateTime<Utc>>,
    pub oldest_unpaid: Option<DateTime<Utc>>,
}

pub async fn agent_money(db: &PgPool, agent: Uuid) -> Result<AgentMoney, ApiError> {
    Ok(sqlx::query_as(&format!(
        "SELECT coalesce(sum({NET}) FILTER (WHERE o.payment_status = 'unpaid'), 0)::bigint AS owed,
                count(*) FILTER (WHERE o.payment_status = 'unpaid') AS owed_orders,
                coalesce(sum({NET}) FILTER (WHERE o.payment_status = 'processing'), 0)::bigint AS processing,
                count(*) FILTER (WHERE o.payment_status = 'processing') AS processing_orders,
                coalesce(sum(ro.amount) FILTER (WHERE o.payment_status = 'paid'), 0)::bigint AS paid,
                count(*) FILTER (WHERE o.payment_status = 'paid') AS paid_orders,
                max(o.paid_on) AS last_paid_on,
                min(coalesce(o.delivered_on, o.created_at)) FILTER (WHERE o.payment_status = 'unpaid') AS oldest_unpaid
         FROM public.orders o LEFT JOIN payments.remittance_order ro ON ro.remittance_id = o.payment_id AND ro.order_id = o._id
         WHERE o.agent_id = $1 AND o.delivery_status = 'delivered' AND o.archived_on IS NULL"
    ))
    .bind(agent)
    .fetch_one(db)
    .await?)
}
