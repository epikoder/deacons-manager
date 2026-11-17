//! The office's overview: counts, money, where orders come from and go, stock
//! at risk. One request, figures worked out in the database.

use std::collections::BTreeMap;

use salvo::prelude::*;
use serde_json::{json, Value};
use sqlx::PgPool;

use crate::{
    error::{Reply, Res},
    rules::region_of,
    state::app,
};

pub fn router() -> Router {
    Router::new().get(overview)
}

async fn rows(db: &PgPool, sql: &str, year: i32) -> Result<Value, sqlx::Error> {
    sqlx::query_scalar(&format!("SELECT coalesce(json_agg(t), '[]'::json)::jsonb FROM ({sql}) t")).bind(year).fetch_one(db).await
}

#[handler]
async fn overview(req: &mut Request, depot: &mut Depot) -> Res {
    let state = app(depot).clone();
    let db = &state.db;
    let this_year: i32 = sqlx::query_scalar("SELECT extract(year FROM now() AT TIME ZONE 'Africa/Lagos')::int").fetch_one(db).await?;
    let year = req.query::<i32>("year").filter(|y| (2020..=2100).contains(y)).unwrap_or(this_year);

    let totals: Value = sqlx::query_scalar(
        "SELECT row_to_json(t)::jsonb FROM (SELECT
            count(*) AS orders,
            count(*) FILTER (WHERE confirmed_on IS NULL AND coalesce(delivery_status,'pending') = 'pending') AS unconfirmed,
            count(*) FILTER (WHERE agent_id IS NULL AND confirmed_on IS NOT NULL AND coalesce(delivery_status,'pending') = 'pending') AS unassigned,
            count(*) FILTER (WHERE agent_id IS NOT NULL AND coalesce(delivery_status,'pending') = 'pending') AS with_agents,
            count(*) FILTER (WHERE delivery_status = 'delivered') AS delivered,
            count(*) FILTER (WHERE delivery_status = 'failed') AS failed,
            coalesce(sum(order_amount) FILTER (WHERE delivery_status = 'delivered'), 0)::bigint AS revenue,
            coalesce(sum(public.affiliate_order_earning(order_amount, books, office_charge, delivery_cost)) FILTER (WHERE delivery_status = 'delivered' AND EXISTS (SELECT 1 FROM public.affiliates a WHERE source ILIKE ANY (a.source_list))), 0)::bigint AS affiliate_earnings,
            coalesce(sum(delivery_cost) FILTER (WHERE delivery_status = 'delivered'), 0)::bigint AS delivery_pay,
            coalesce(sum(office_charge) FILTER (WHERE delivery_status = 'delivered'), 0)::bigint AS office_charges
          FROM public.orders WHERE archived_on IS NULL AND extract(year FROM created_at AT TIME ZONE 'Africa/Lagos') = $1) t",
    )
    .bind(year)
    .fetch_one(db)
    .await?;

    // Money agents still have to turn in (all time: a debt doesn't end with the year) and what came in this year.
    let money: Value = sqlx::query_scalar(
        "SELECT row_to_json(t)::jsonb FROM (SELECT
            coalesce(sum(greatest(o.order_amount - greatest(coalesce(o.delivery_cost, 0), 0), 0)) FILTER (WHERE o.payment_status = 'unpaid'), 0)::bigint AS owed,
            count(*) FILTER (WHERE o.payment_status = 'unpaid') AS owed_orders,
            coalesce(sum(greatest(o.order_amount - greatest(coalesce(o.delivery_cost, 0), 0), 0)) FILTER (WHERE o.payment_status = 'processing'), 0)::bigint AS processing,
            coalesce(sum(ro.amount) FILTER (WHERE o.payment_status = 'paid' AND extract(year FROM o.paid_on AT TIME ZONE 'Africa/Lagos')::int = $1), 0)::bigint AS paid_year
          FROM public.orders o LEFT JOIN payments.remittance_order ro ON ro.remittance_id = o.payment_id AND ro.order_id = o._id
          WHERE o.delivery_status = 'delivered' AND o.archived_on IS NULL AND o.agent_id IS NOT NULL) t",
    )
    .bind(year)
    .fetch_one(db)
    .await?;

    let months = rows(
        db,
        "SELECT to_char(m, 'YYYY-MM') AS month, count(o._id) AS orders, count(o._id) FILTER (WHERE o.delivery_status = 'delivered') AS delivered, coalesce(sum(o.order_amount) FILTER (WHERE o.delivery_status = 'delivered'), 0)::bigint AS revenue
         FROM generate_series(make_timestamp($1, 1, 1, 0, 0, 0), make_timestamp($1, 12, 1, 0, 0, 0), '1 month') m
         LEFT JOIN public.orders o ON date_trunc('month', o.created_at AT TIME ZONE 'Africa/Lagos') = m AND o.archived_on IS NULL GROUP BY m ORDER BY m",
        year,
    )
    .await?;

    let sources = rows(
        db,
        "SELECT source, count(*) AS orders, count(*) FILTER (WHERE delivery_status = 'delivered') AS delivered,
                coalesce(sum(order_amount) FILTER (WHERE delivery_status = 'delivered'), 0)::bigint AS revenue
         FROM public.orders WHERE archived_on IS NULL AND extract(year FROM created_at AT TIME ZONE 'Africa/Lagos') = $1 GROUP BY source ORDER BY 2 DESC",
        year,
    )
    .await?;

    let states_v = rows(
        db,
        "SELECT state, count(*) AS orders, count(*) FILTER (WHERE delivery_status = 'delivered') AS delivered, count(*) FILTER (WHERE coalesce(delivery_status,'pending') = 'pending') AS pending
         FROM public.orders WHERE archived_on IS NULL AND state <> '' AND extract(year FROM created_at AT TIME ZONE 'Africa/Lagos') = $1 GROUP BY state ORDER BY 2 DESC",
        year,
    )
    .await?;
    // States group into the six regions.
    let mut regions: BTreeMap<&'static str, (i64, i64, i64)> = BTreeMap::new();
    let states_out: Vec<Value> = states_v
        .as_array()
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .map(|mut s| {
            let name = s["state"].as_str().unwrap_or("").to_string();
            let r = region_of(&name);
            let e = regions.entry(r).or_default();
            e.0 += s["orders"].as_i64().unwrap_or(0);
            e.1 += s["delivered"].as_i64().unwrap_or(0);
            e.2 += s["pending"].as_i64().unwrap_or(0);
            s["region"] = json!(r);
            s
        })
        .collect();
    let mut regions: Vec<Value> = regions.into_iter().map(|(r, (o, d, p))| json!({ "region": r, "orders": o, "delivered": d, "pending": p })).collect();
    regions.sort_by_key(|r| std::cmp::Reverse(r["orders"].as_i64().unwrap_or(0)));

    let stock: Value = sqlx::query_scalar(
        "SELECT json_build_object(
            'books_held', coalesce((SELECT sum(qty) FROM stock.entry WHERE voided_at IS NULL), 0),
            'agents_negative', (SELECT count(DISTINCT agent_id) FROM (SELECT agent_id FROM stock.entry WHERE voided_at IS NULL GROUP BY agent_id, subject HAVING sum(qty) < 0) x),
            'open_counts', (SELECT count(*) FROM stock.count WHERE status = 'open'),
            'agents', (SELECT count(*) FROM public.agents))::jsonb",
    )
    .fetch_one(db)
    .await?;

    let recent = sqlx::query_scalar::<_, Value>(
        "SELECT coalesce(json_agg(t), '[]'::json)::jsonb FROM (SELECT _id AS id, id AS number, source, fullname, state, item, order_amount, coalesce(delivery_status,'pending') AS delivery_status, created_at
           FROM public.orders WHERE archived_on IS NULL ORDER BY created_at DESC LIMIT 8) t",
    )
    .fetch_one(db)
    .await?;

    let years: Vec<i32> = sqlx::query_scalar("SELECT DISTINCT extract(year FROM created_at AT TIME ZONE 'Africa/Lagos')::int FROM public.orders ORDER BY 1 DESC").fetch_all(db).await?;
    Ok(Reply::ok(json!({ "year": year, "years": years, "totals": totals, "money": money, "months": months, "sources": sources, "states": states_out, "regions": regions, "stock": stock, "recent": recent, "site_problems": crate::modules::health::problems(db).await? })))
}
