//! Command line: mark delivered orders as already paid for. For the day this feature starts, when every order
//! delivered before it was settled the old way. It writes one `backfill` payment per agent (dated when each order was
//! delivered, so past months read as paid) and shows what it would do first.

use anyhow::{bail, Context, Result};
use chrono::NaiveDate;
use sqlx::PgPool;
use uuid::Uuid;

use super::mark_paid;
use crate::audit::Actor;

fn flag(args: &[String], name: &str) -> Option<String> {
    args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned()
}

/// `deacons-server mark-paid (--all | --before YYYY-MM-DD) [--agent <id|email|phone|name>] [--yes]`
///
/// Without `--yes` nothing is changed; it only says what would be.
pub async fn mark_all_paid(db: &PgPool, args: &[String]) -> Result<()> {
    let all = args.iter().any(|a| a == "--all");
    let before: Option<NaiveDate> = match flag(args, "--before") {
        Some(d) => Some(d.parse().with_context(|| format!("--before wants a date like 2026-01-31, not {d:?}"))?),
        None => None,
    };
    if all == before.is_some() {
        bail!("say which orders: --all (every delivered order) or --before YYYY-MM-DD (delivered on or before that day)");
    }
    let apply = args.iter().any(|a| a == "--yes");

    let agent: Option<(Uuid, String)> = match flag(args, "--agent") {
        None => None,
        Some(who) => {
            let who = who.trim().to_string();
            let found: Vec<(Uuid, String)> = sqlx::query_as(
                "SELECT a.id, a.fullname FROM public.agents a LEFT JOIN stock.agent_account l ON l.agent_id = a.id
                 WHERE a.id::text = $1 OR lower(a.email) = lower($1) OR lower(l.email) = lower($1) OR a.phone = $1 OR lower(a.fullname) = lower($1)",
            )
            .bind(&who)
            .fetch_all(db)
            .await?;
            match found.len() {
                0 => bail!("no agent matches {who:?}"),
                1 => Some(found.into_iter().next().unwrap()),
                n => bail!("{n} agents match {who:?}; use the agent's id"),
            }
        }
    };

    let mut tx = db.begin().await?;
    let ids: Vec<Uuid> = sqlx::query_scalar(
        "SELECT o._id FROM public.orders o WHERE o.delivery_status = 'delivered' AND o.archived_on IS NULL AND o.agent_id IS NOT NULL AND o.payment_status = 'unpaid'
           AND ($1::uuid IS NULL OR o.agent_id = $1) AND ($2::date IS NULL OR (coalesce(o.delivered_on, o.created_at) AT TIME ZONE 'Africa/Lagos')::date <= $2)",
    )
    .bind(agent.as_ref().map(|a| a.0))
    .bind(before)
    .fetch_all(&mut *tx)
    .await?;
    let who = Actor::system("command line");
    let done = mark_paid(&mut tx, &ids, None, true, "Marked paid from the command line", &who).await?;

    let scope = match (&agent, before) {
        (Some((_, n)), Some(d)) => format!("{n}'s orders delivered on or before {d}"),
        (Some((_, n)), None) => format!("all of {n}'s delivered orders"),
        (None, Some(d)) => format!("every agent's orders delivered on or before {d}"),
        (None, None) => "every delivered order".to_string(),
    };
    println!("{} order(s) of {scope}, ₦{} in all, across {} agent(s).", done.marked, done.amount, done.agents);
    if !done.skipped.is_empty() {
        println!("{} skipped.", done.skipped.len());
    }
    if done.marked == 0 {
        tx.rollback().await?;
        println!("Nothing to mark: no unpaid delivered orders match.");
        return Ok(());
    }
    if !apply {
        tx.rollback().await?;
        println!("Nothing was changed. Run it again with --yes to mark them paid.");
        return Ok(());
    }
    tx.commit().await?;
    crate::audit::log(db, &who, "mark_orders_paid", "payment", "", serde_json::json!({ "orders": done.marked, "amount": done.amount, "agents": done.agents, "by": "command line" })).await;
    println!("Marked paid.");
    Ok(())
}
