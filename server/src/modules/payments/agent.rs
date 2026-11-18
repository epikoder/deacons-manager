//! An agent turning in their money: which delivered orders are still to be turned in, paying for several at once,
//! and the payments they have made. Everything here is scoped to the signed-in agent.

use salvo::prelude::*;
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::FromRow;
use uuid::Uuid;

use super::{agent_money, fetch, orders_of, reconcile_soon, settle, start_online, Remittance, NET, REMITTANCE_SELECT};
use crate::{
    audit, auth,
    error::{ApiError, Reply, Res},
    state::app,
    util::paging,
};

pub fn router() -> Router {
    Router::new()
        .get(history)
        .post(start)
        .push(Router::with_path("due").get(due))
        .push(Router::with_path("{id}").get(show))
        .push(Router::with_path("{id}/verify").post(verify))
        .push(Router::with_path("{id}/resume").post(resume))
        .push(Router::with_path("{id}/cancel").post(cancel))
}

fn payment_id(req: &Request) -> Result<Uuid, ApiError> {
    req.param::<String>("id").and_then(|s| Uuid::parse_str(&s).ok()).ok_or_else(|| ApiError::bad("that isn't a valid payment id"))
}

#[derive(Serialize, FromRow)]
struct Due {
    id: Uuid,
    number: String,
    fullname: Option<String>,
    state: String,
    order_amount: i32,
    delivery_cost: i32,
    /// False until the office has set the agent's delivery pay on this order; it can't be paid for online before.
    pay_set: bool,
    amount: i64,
    delivered_on: Option<chrono::DateTime<chrono::Utc>>,
    payment_status: String,
    payment_id: Option<Uuid>,
}

/// Delivered orders still to be turned in (and those in a payment that's open), oldest first, with what each comes to.
#[handler]
async fn due(depot: &mut Depot) -> Res {
    let state = app(depot).clone();
    let me = auth::agent(depot)?.clone();
    reconcile_soon(&state, Some(me.agent_id));
    let rows: Vec<Due> = sqlx::query_as(&format!(
        "SELECT o._id AS id, o.id AS number, o.fullname, o.state, o.order_amount, greatest(coalesce(o.delivery_cost, 0), 0) AS delivery_cost, (o.delivery_cost IS NOT NULL) AS pay_set, {NET}::bigint AS amount, o.delivered_on, o.payment_status, o.payment_id
         FROM public.orders o WHERE o.agent_id = $1 AND o.delivery_status = 'delivered' AND o.archived_on IS NULL AND o.payment_status <> 'paid' ORDER BY o.delivered_on NULLS LAST, o.id LIMIT 1000"
    ))
    .bind(me.agent_id)
    .fetch_all(&state.db)
    .await?;
    let open: Option<Remittance> = sqlx::query_as(&format!("{REMITTANCE_SELECT} WHERE r.agent_id = $1 AND r.method = 'paystack' AND r.status = 'pending' ORDER BY r.created_at DESC LIMIT 1")).bind(me.agent_id).fetch_optional(&state.db).await?;
    Ok(Reply::ok(json!({ "orders": rows, "money": agent_money(&state.db, me.agent_id).await?, "open": open, "online": state.cfg.paystack.enabled() })))
}

#[handler]
async fn history(req: &mut Request, depot: &mut Depot) -> Res {
    let state = app(depot).clone();
    let me = auth::agent(depot)?.clone();
    let (page, per, offset) = paging(req.query("page"), req.query("per_page"));
    let (total,): (i64,) = sqlx::query_as("SELECT count(*) FROM payments.remittance WHERE agent_id = $1 AND status <> 'failed'").bind(me.agent_id).fetch_one(&state.db).await?;
    let rows: Vec<Remittance> = sqlx::query_as(&format!("{REMITTANCE_SELECT} WHERE r.agent_id = $1 AND r.status <> 'failed' ORDER BY r.created_at DESC LIMIT $2 OFFSET $3")).bind(me.agent_id).bind(per).bind(offset).fetch_all(&state.db).await?;
    Ok(Reply::ok(json!({ "rows": rows, "total": total, "page": page, "per_page": per })))
}

async fn own(db: &sqlx::PgPool, agent: Uuid, id: Uuid) -> Result<Remittance, ApiError> {
    let p = fetch(db, id).await?;
    if p.agent_id != agent {
        return Err(ApiError::not_found("that payment isn't yours"));
    }
    Ok(p)
}

#[handler]
async fn show(req: &mut Request, depot: &mut Depot) -> Res {
    let state = app(depot).clone();
    let me = auth::agent(depot)?.clone();
    let id = payment_id(req)?;
    let p = own(&state.db, me.agent_id, id).await?;
    Ok(Reply::ok(json!({ "payment": p, "orders": orders_of(&state.db, id).await? })))
}

#[derive(Deserialize)]
struct StartBody {
    order_ids: Vec<Uuid>,
}

/// Opens one online payment for the chosen orders. The browser then opens Paystack's checkout with what comes back.
#[handler]
async fn start(req: &mut Request, depot: &mut Depot) -> Res {
    let state = app(depot).clone();
    let me = auth::agent(depot)?.clone();
    let b: StartBody = req.parse_json().await?;
    if !state.allow(&format!("pay-start:{}", me.agent_id), 20, std::time::Duration::from_secs(600)) {
        return Err(ApiError::TooMany("too many payments started, wait a few minutes".into()));
    }
    let who = auth::principal(depot)?.actor();
    let s = start_online(&state, &me, b.order_ids, &who).await?;
    audit::log(&state.db, &who, "start_payment", "payment", &s.id.to_string(), json!({ "amount": s.amount, "orders": s.order_count, "reference": s.reference })).await;
    Ok(Reply::ok(s))
}

/// After the checkout closes: asks Paystack what happened and settles the orders if the money arrived.
#[handler]
async fn verify(req: &mut Request, depot: &mut Depot) -> Res {
    let state = app(depot).clone();
    let me = auth::agent(depot)?.clone();
    let id = payment_id(req)?;
    own(&state.db, me.agent_id, id).await?;
    let p = settle(&state, id, false).await?;
    Ok(Reply::ok(json!({ "payment": p, "orders": orders_of(&state.db, id).await? })))
}

/// Opens the checkout again for a payment that was started and not finished.
#[handler]
async fn resume(req: &mut Request, depot: &mut Depot) -> Res {
    let state = app(depot).clone();
    let me = auth::agent(depot)?.clone();
    let id = payment_id(req)?;
    let p = own(&state.db, me.agent_id, id).await?;
    // It may have been paid in the meantime.
    let p = if p.status == "pending" { settle(&state, id, false).await? } else { p };
    if p.status != "pending" || p.method != "paystack" {
        return Err(ApiError::conflict(if p.status == "success" { "this payment has already gone through" } else { "this payment is no longer open. Choose your orders again" }));
    }
    let code: Option<String> = sqlx::query_scalar("SELECT access_code FROM payments.remittance WHERE id = $1").bind(id).fetch_one(&state.db).await?;
    let Some(access_code) = code else {
        return Err(ApiError::conflict("this payment never got started. Cancel it and choose your orders again"));
    };
    Ok(Reply::ok(json!({ "id": id, "reference": p.reference, "access_code": access_code, "public_key": state.cfg.paystack.public_key, "amount": p.amount, "order_count": p.order_count, "email": me.email })))
}

/// Gives up on an open payment: its orders can be chosen again. If the money did arrive, it is settled instead.
#[handler]
async fn cancel(req: &mut Request, depot: &mut Depot) -> Res {
    let state = app(depot).clone();
    let me = auth::agent(depot)?.clone();
    let id = payment_id(req)?;
    own(&state.db, me.agent_id, id).await?;
    let p = settle(&state, id, true).await?;
    audit::log(&state.db, &auth::principal(depot)?.actor(), "cancel_payment", "payment", &id.to_string(), json!({ "status": p.status })).await;
    Ok(Reply::ok(json!({ "payment": p, "orders": orders_of(&state.db, id).await? })))
}
