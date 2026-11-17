//! Records out as CSV: orders, agents, the stock ledger, differences found at
//! stocktakes, affiliates and earnings. Opens in Excel; values that a
//! spreadsheet would run as a formula are neutralised.

use salvo::prelude::*;
use serde_json::Value;
use sqlx::FromRow;

use crate::{
    auth,
    audit,
    error::{ApiError, Reply, Res},
    modules::{
        orders::{OrderFilter, ORDER_SELECT, ORDER_WHERE, OrderRow},
        payments,
        stock::{self, EntryRow},
    },
    state::app,
};

pub fn router() -> Router {
    Router::new()
        .push(Router::with_path("orders.csv").get(orders_csv))
        .push(Router::with_path("agents.csv").get(agents_csv))
        .push(Router::with_path("stock-ledger.csv").get(ledger_export))
        .push(Router::with_path("variances.csv").get(variances_csv))
        .push(Router::with_path("affiliates.csv").get(affiliates_csv))
        .push(Router::with_path("earnings.csv").get(earnings_csv))
        .push(Router::with_path("payments.csv").get(payments_csv))
        .push(Router::with_path("payment-orders.csv").get(payment_lines_csv))
}

pub fn today() -> String {
    chrono::Utc::now().with_timezone(&chrono::FixedOffset::east_opt(3600).unwrap()).format("%Y-%m-%d").to_string()
}

/// A time as the CSV files print it: Lagos time (the business's own clock), to the minute.
pub fn stamp(t: Option<chrono::DateTime<chrono::Utc>>) -> String {
    stamp_utc(t)
}

pub fn stamp_utc(t: Option<chrono::DateTime<chrono::Utc>>) -> String {
    t.map(|t| t.with_timezone(&chrono::FixedOffset::east_opt(3600).unwrap()).format("%Y-%m-%d %H:%M").to_string()).unwrap_or_default()
}

pub fn books_text(v: &Option<Value>) -> String {
    v.as_ref().and_then(|v| v.as_object()).map(|m| m.iter().map(|(k, n)| format!("{k} x{n}")).collect::<Vec<_>>().join("; ")).unwrap_or_default()
}

/// A cell a spreadsheet won't treat as a formula.
fn safe(cell: String) -> String {
    match cell.chars().next() {
        Some('=' | '+' | '-' | '@' | '\t' | '\r') if cell.parse::<f64>().is_err() => format!("'{cell}"),
        _ => cell,
    }
}

pub fn to_csv(headers: &[&str], rows: Vec<Vec<String>>) -> Result<Vec<u8>, ApiError> {
    let mut w = csv::Writer::from_writer(vec![0xEF, 0xBB, 0xBF]); // a BOM, so Excel reads it as UTF-8
    w.write_record(headers).map_err(ApiError::internal)?;
    for r in rows {
        w.write_record(r.into_iter().map(safe)).map_err(ApiError::internal)?;
    }
    w.into_inner().map_err(ApiError::internal)
}

pub fn ledger_csv(rows: Vec<EntryRow>, with_agent: bool) -> Result<Vec<u8>, ApiError> {
    let mut headers = vec!["When", "Kind", "Book", "Change", "Order", "Amount taken", "Party", "Note", "By", "Voided", "Void reason"];
    if with_agent {
        headers.insert(1, "Agent");
    }
    let data = rows
        .into_iter()
        .map(|e| {
            let mut r = vec![
                stamp_utc(Some(e.created_at)),
                e.kind,
                e.subject,
                e.qty.to_string(),
                e.order_id.map(|o| o.to_string()).unwrap_or_default(),
                e.amount.map(|a| a.to_string()).unwrap_or_default(),
                e.party,
                e.note,
                e.actor_name,
                stamp_utc(e.voided_at),
                e.void_reason.unwrap_or_default(),
            ];
            if with_agent {
                r.insert(1, e.agent);
            }
            r
        })
        .collect();
    to_csv(&headers, data)
}

async fn record(depot: &Depot, what: &str) {
    let state = app(depot);
    if let Ok(p) = auth::principal(depot) {
        audit::log(&state.db, &p.actor(), "export", "export", what, serde_json::json!({})).await;
    }
}

#[handler]
async fn orders_csv(req: &mut Request, depot: &mut Depot) -> Res {
    let state = app(depot).clone();
    let f = OrderFilter::from_request(req);
    let rows: Vec<OrderRow> = f.bind(sqlx::query_as(&format!("{ORDER_SELECT}{ORDER_WHERE} ORDER BY o.created_at DESC, o._id LIMIT 50000"))).fetch_all(&state.db).await?;
    let data = rows
        .into_iter()
        .map(|o| {
            vec![
                o.source,
                o.number,
                stamp(o.created_at),
                o.fullname.unwrap_or_default(),
                o.phone.unwrap_or_default(),
                o.email.unwrap_or_default(),
                o.state,
                o.address.unwrap_or_default(),
                o.item,
                books_text(&o.books),
                o.order_amount.to_string(),
                o.office_charge.map(|v| v.to_string()).unwrap_or_default(),
                o.delivery_cost.map(|v| v.to_string()).unwrap_or_default(),
                o.earning.map(|v| v.to_string()).unwrap_or_default(),
                o.delivery_status.clone().unwrap_or_default(),
                o.agent_name.unwrap_or_default(),
                stamp(o.confirmed_on),
                stamp(o.assigned_on),
                stamp(o.delivered_on),
                o.failed_reason.unwrap_or_default(),
                o.note.unwrap_or_default(),
                if o.delivery_status.as_deref() == Some("delivered") { o.payment_status.clone() } else { String::new() },
                o.amount_due.map(|v| v.to_string()).unwrap_or_default(),
                o.paid_amount.map(|v| v.to_string()).unwrap_or_default(),
                stamp(o.paid_on),
                o.payment_reference.unwrap_or_default(),
            ]
        })
        .collect();
    let bytes = to_csv(
        &["Source", "Order", "Placed", "Customer", "Phone", "Email", "State", "Address", "Item", "Books", "Amount", "Office charge", "Delivery pay", "Affiliate earning", "Status", "Agent", "Confirmed", "Assigned", "Delivered", "Failed because", "Note", "Payment", "To turn in", "Turned in", "Paid on", "Payment reference"],
        data,
    )?;
    record(depot, "orders").await;
    Ok(Reply::csv(format!("orders-{}.csv", today()), bytes))
}

#[derive(FromRow)]
struct AgentExport {
    fullname: String,
    phone: String,
    email: Option<String>,
    state: String,
    held: i64,
    pending: i64,
    delivered: i64,
    failed: i64,
    pay: i64,
    open_counts: i64,
    owed: i64,
    paid: i64,
}

#[handler]
async fn agents_csv(depot: &mut Depot) -> Res {
    let state = app(depot).clone();
    let rows: Vec<AgentExport> = sqlx::query_as(
        "SELECT a.fullname, a.phone, a.email, a.state,
            coalesce((SELECT sum(qty) FROM stock.entry e WHERE e.agent_id = a.id AND e.voided_at IS NULL), 0)::bigint AS held,
            (SELECT count(*) FROM public.orders o WHERE o.agent_id = a.id AND o.archived_on IS NULL AND coalesce(o.delivery_status,'pending') = 'pending') AS pending,
            (SELECT count(*) FROM public.orders o WHERE o.agent_id = a.id AND o.archived_on IS NULL AND o.delivery_status = 'delivered') AS delivered,
            (SELECT count(*) FROM public.orders o WHERE o.agent_id = a.id AND o.archived_on IS NULL AND o.delivery_status = 'failed') AS failed,
            coalesce((SELECT sum(delivery_cost) FROM public.orders o WHERE o.agent_id = a.id AND o.delivery_status = 'delivered'), 0)::bigint AS pay,
            (SELECT count(*) FROM stock.count c WHERE c.agent_id = a.id AND c.status = 'open') AS open_counts,
            coalesce((SELECT sum(greatest(o.order_amount - greatest(coalesce(o.delivery_cost, 0), 0), 0)) FROM public.orders o WHERE o.agent_id = a.id AND o.archived_on IS NULL AND o.delivery_status = 'delivered' AND o.payment_status <> 'paid'), 0)::bigint AS owed,
            coalesce((SELECT sum(ro.amount) FROM public.orders o JOIN payments.remittance_order ro ON ro.remittance_id = o.payment_id AND ro.order_id = o._id WHERE o.agent_id = a.id AND o.payment_status = 'paid'), 0)::bigint AS paid
         FROM public.agents a ORDER BY lower(a.fullname)",
    )
    .fetch_all(&state.db)
    .await?;
    let data = rows.into_iter().map(|a| vec![a.fullname, a.phone, a.email.unwrap_or_default(), a.state, a.held.to_string(), a.pending.to_string(), a.delivered.to_string(), a.failed.to_string(), a.pay.to_string(), a.open_counts.to_string(), a.owed.to_string(), a.paid.to_string()]).collect();
    let bytes = to_csv(&["Agent", "Phone", "Email", "State", "Books held", "Open orders", "Delivered", "Failed", "Delivery pay", "Open stock differences", "Owes the office", "Turned in"], data)?;
    record(depot, "agents").await;
    Ok(Reply::csv(format!("agents-{}.csv", today()), bytes))
}

#[handler]
async fn ledger_export(req: &mut Request, depot: &mut Depot) -> Res {
    let state = app(depot).clone();
    let agent: Option<uuid::Uuid> = req.query::<String>("agent_id").and_then(|s| uuid::Uuid::parse_str(&s).ok());
    let kind = req.query::<String>("kind").unwrap_or_default();
    let subject = req.query::<String>("subject").unwrap_or_default();
    let from: Option<chrono::NaiveDate> = req.query::<String>("from").and_then(|s| s.parse().ok());
    let to: Option<chrono::NaiveDate> = req.query::<String>("to").and_then(|s| s.parse().ok());
    let rows: Vec<EntryRow> = sqlx::query_as(&format!("{}{} ORDER BY e.created_at LIMIT 100000", stock::ENTRY_SELECT, stock::ENTRY_FILTER)).bind(agent).bind(&kind).bind(&subject).bind(from).bind(to).bind(true).fetch_all(&state.db).await?;
    let bytes = ledger_csv(rows, true)?;
    record(depot, "stock-ledger").await;
    Ok(Reply::csv(format!("stock-ledger-{}.csv", today()), bytes))
}

#[handler]
async fn variances_csv(depot: &mut Depot) -> Res {
    let state = app(depot).clone();
    let rows: Vec<stock::CountRow> = sqlx::query_as(&format!("{} ORDER BY c.created_at DESC LIMIT 50000", stock::COUNT_SELECT)).fetch_all(&state.db).await?;
    let data = rows
        .into_iter()
        .map(|c| {
            let fmt = |v: &Value| v.as_object().map(|m| m.iter().map(|(k, n)| format!("{k}: {n}")).collect::<Vec<_>>().join("; ")).unwrap_or_default();
            vec![stamp_utc(Some(c.created_at)), c.agent.clone(), fmt(&c.counted), fmt(&c.expected), fmt(&c.variance), c.status.clone(), c.note.clone(), c.reviewed_by.clone().unwrap_or_default(), stamp_utc(c.reviewed_at), c.review_note.clone().unwrap_or_default()]
        })
        .collect();
    let bytes = to_csv(&["Counted on", "Agent", "Agent says", "Ledger says", "Difference", "Status", "Agent's note", "Reviewed by", "Reviewed on", "Review note"], data)?;
    record(depot, "variances").await;
    Ok(Reply::csv(format!("stock-differences-{}.csv", today()), bytes))
}

#[derive(FromRow)]
struct AffiliateExport {
    fullname: String,
    phone: String,
    email: Option<String>,
    slug: Option<String>,
    sources: String,
    orders: i64,
    delivered: i64,
    revenue: i64,
    earned: i64,
}

const AFFILIATE_FIGURES: &str = "SELECT a.fullname, a.phone, a.email, s.slug, array_to_string(a.source_list, ', ') AS sources,
    (SELECT count(*) FROM public.orders o WHERE o.source ILIKE ANY (a.source_list) AND o.archived_on IS NULL) AS orders,
    (SELECT count(*) FROM public.orders o WHERE o.source ILIKE ANY (a.source_list) AND o.delivery_status = 'delivered') AS delivered,
    coalesce((SELECT sum(o.order_amount) FROM public.orders o WHERE o.source ILIKE ANY (a.source_list) AND o.delivery_status = 'delivered'), 0)::bigint AS revenue,
    coalesce((SELECT sum(public.affiliate_order_earning(o.order_amount, o.books, o.office_charge, o.delivery_cost)) FROM public.orders o WHERE o.source ILIKE ANY (a.source_list) AND o.delivery_status = 'delivered'), 0)::bigint AS earned
    FROM public.affiliates a LEFT JOIN affiliates.site s ON s.affiliate_id = a.id ORDER BY lower(a.fullname)";

#[handler]
async fn affiliates_csv(depot: &mut Depot) -> Res {
    let state = app(depot).clone();
    let rows: Vec<AffiliateExport> = sqlx::query_as(AFFILIATE_FIGURES).fetch_all(&state.db).await?;
    let data = rows.into_iter().map(|a| vec![a.fullname, a.phone, a.email.unwrap_or_default(), a.slug.unwrap_or_default(), a.sources, a.orders.to_string(), a.delivered.to_string(), a.revenue.to_string(), a.earned.to_string()]).collect();
    let bytes = to_csv(&["Affiliate", "Phone", "Email", "Storefront", "Order sources", "Orders", "Delivered", "Revenue delivered", "Earned"], data)?;
    record(depot, "affiliates").await;
    Ok(Reply::csv(format!("affiliates-{}.csv", today()), bytes))
}

#[derive(FromRow)]
struct EarningRow {
    month: String,
    affiliate: String,
    delivered: i64,
    revenue: i64,
    earned: i64,
}

/// Delivered orders by month and affiliate: what each is owed. A delivered order with no delivery time (imported
/// ones can lack it) is counted in the month it was placed, so the rows always add up to what the affiliates earned.
#[handler]
async fn earnings_csv(depot: &mut Depot) -> Res {
    let state = app(depot).clone();
    let rows: Vec<EarningRow> = sqlx::query_as(
        "SELECT to_char(coalesce(o.delivered_on, o.created_at) AT TIME ZONE 'Africa/Lagos', 'YYYY-MM') AS month, a.fullname AS affiliate, count(*) AS delivered, sum(o.order_amount)::bigint AS revenue,
                sum(public.affiliate_order_earning(o.order_amount, o.books, o.office_charge, o.delivery_cost))::bigint AS earned
         FROM public.orders o JOIN public.affiliates a ON o.source ILIKE ANY (a.source_list)
         WHERE o.delivery_status = 'delivered' GROUP BY 1, a.id ORDER BY 1 DESC, 2",
    )
    .fetch_all(&state.db)
    .await?;
    let data = rows.into_iter().map(|r| vec![r.month, r.affiliate, r.delivered.to_string(), r.revenue.to_string(), r.earned.to_string()]).collect();
    let bytes = to_csv(&["Month", "Affiliate", "Delivered orders", "Revenue", "Earned"], data)?;
    record(depot, "earnings").await;
    Ok(Reply::csv(format!("earnings-{}.csv", today()), bytes))
}

/// Payments received (and started), one row each, newest first. Takes the same filters as the payments list.
#[handler]
async fn payments_csv(req: &mut Request, depot: &mut Depot) -> Res {
    let state = app(depot).clone();
    let s = |k: &str| req.query::<String>(k).unwrap_or_default().trim().to_string();
    let (status, method) = (s("status"), s("method"));
    let agent: Option<uuid::Uuid> = req.query::<String>("agent_id").and_then(|v| uuid::Uuid::parse_str(&v).ok());
    let from: Option<chrono::NaiveDate> = req.query::<String>("from").and_then(|v| v.parse().ok());
    let to: Option<chrono::NaiveDate> = req.query::<String>("to").and_then(|v| v.parse().ok());
    let rows: Vec<payments::Remittance> = sqlx::query_as(&format!(
        "{} WHERE ($1 = '' OR r.status = $1) AND ($2 = '' OR r.method = $2) AND ($3::uuid IS NULL OR r.agent_id = $3)
           AND ($4::date IS NULL OR (r.created_at AT TIME ZONE 'Africa/Lagos')::date >= $4) AND ($5::date IS NULL OR (r.created_at AT TIME ZONE 'Africa/Lagos')::date <= $5) ORDER BY r.created_at DESC LIMIT 50000",
        payments::REMITTANCE_SELECT
    ))
    .bind(&status)
    .bind(&method)
    .bind(agent)
    .bind(from)
    .bind(to)
    .fetch_all(&state.db)
    .await?;
    let data = rows
        .into_iter()
        .map(|p| vec![stamp_utc(Some(p.created_at)), p.reference, p.agent_name, p.method, p.status, p.order_count.to_string(), p.amount.to_string(), p.channel.unwrap_or_default(), stamp_utc(p.paid_at), p.note, p.actor_name])
        .collect();
    let bytes = to_csv(&["Started", "Reference", "Agent", "How", "Status", "Orders", "Amount", "Channel", "Paid on", "Note", "By"], data)?;
    record(depot, "payments").await;
    Ok(Reply::csv(format!("payments-{}.csv", today()), bytes))
}

#[derive(FromRow)]
struct LineRow {
    reference: String,
    agent: String,
    method: String,
    paid_at: Option<chrono::DateTime<chrono::Utc>>,
    number: String,
    source: String,
    customer: Option<String>,
    delivered_on: Option<chrono::DateTime<chrono::Utc>>,
    order_amount: i32,
    delivery_cost: i32,
    amount: i32,
}

/// Every order turned in, one row each, with the payment it was in (successful payments only).
#[handler]
async fn payment_lines_csv(req: &mut Request, depot: &mut Depot) -> Res {
    let state = app(depot).clone();
    let agent: Option<uuid::Uuid> = req.query::<String>("agent_id").and_then(|v| uuid::Uuid::parse_str(&v).ok());
    let from: Option<chrono::NaiveDate> = req.query::<String>("from").and_then(|v| v.parse().ok());
    let to: Option<chrono::NaiveDate> = req.query::<String>("to").and_then(|v| v.parse().ok());
    let rows: Vec<LineRow> = sqlx::query_as(
        "SELECT r.reference, a.fullname AS agent, r.method, o.paid_on AS paid_at, o.id AS number, o.source, o.fullname AS customer, o.delivered_on, ro.order_amount, ro.delivery_cost, ro.amount
         FROM payments.remittance_order ro JOIN payments.remittance r ON r.id = ro.remittance_id AND r.status = 'success' JOIN public.agents a ON a.id = r.agent_id JOIN public.orders o ON o._id = ro.order_id AND o.payment_id = r.id
         WHERE ($1::uuid IS NULL OR r.agent_id = $1) AND ($2::date IS NULL OR (o.paid_on AT TIME ZONE 'Africa/Lagos')::date >= $2) AND ($3::date IS NULL OR (o.paid_on AT TIME ZONE 'Africa/Lagos')::date <= $3)
         ORDER BY o.paid_on DESC, o.id LIMIT 200000",
    )
    .bind(agent)
    .bind(from)
    .bind(to)
    .fetch_all(&state.db)
    .await?;
    let data = rows
        .into_iter()
        .map(|l| vec![stamp_utc(l.paid_at), l.reference, l.agent, l.method, l.source, l.number, l.customer.unwrap_or_default(), stamp_utc(l.delivered_on), l.order_amount.to_string(), l.delivery_cost.to_string(), l.amount.to_string()])
        .collect();
    let bytes = to_csv(&["Paid on", "Payment", "Agent", "How", "Source", "Order", "Customer", "Delivered", "Order amount", "Delivery pay kept", "Turned in"], data)?;
    record(depot, "payment-orders").await;
    Ok(Reply::csv(format!("payment-orders-{}.csv", today()), bytes))
}
