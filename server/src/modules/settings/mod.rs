//! The values the office edits once for everything (book cost, the office's
//! cut, the WhatsApp group...) and the affiliate sites orders are pulled from.

use std::collections::BTreeMap;

use salvo::prelude::*;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sqlx::{FromRow, PgPool};

use crate::{
    audit, auth,
    error::{ApiError, Reply, Res},
    modules::sync,
    state::app,
};

pub fn router() -> Router {
    Router::new().get(get_all).put(put_all)
}

pub fn sources_router() -> Router {
    Router::new()
        .get(list_sources)
        .post(save_source)
        .push(Router::with_path("{id}").put(save_source))
        .push(Router::with_path("{id}/pull").post(pull_now))
        .push(Router::with_path("{id}/archive").post(archive_source))
        .push(Router::with_path("{id}/restore").post(restore_source))
}

// ── Reading values (used all over the server) ───────────────────────────────

pub async fn get_value(db: &PgPool, key: &str) -> Option<Value> {
    sqlx::query_scalar::<_, Value>("SELECT value FROM server.setting WHERE key = $1").bind(key).fetch_optional(db).await.ok().flatten()
}

pub async fn get_i64(db: &PgPool, key: &str, default: i64) -> i64 {
    get_value(db, key).await.and_then(|v| v.as_i64().or_else(|| v.as_str().and_then(|s| s.parse().ok()))).unwrap_or(default)
}

pub async fn get_string(db: &PgPool, key: &str) -> String {
    get_value(db, key).await.and_then(|v| v.as_str().map(|s| s.to_string())).unwrap_or_default()
}

/// What one book costs: kept in `public.configs` where the earning formulas
/// in the database read it too.
pub async fn book_cost(db: &PgPool) -> i64 {
    let v: Option<Option<String>> = sqlx::query_scalar("SELECT value #>> '{}' FROM public.configs WHERE name = 'book_cost'").fetch_optional(db).await.ok().flatten();
    v.flatten().and_then(|s| s.trim().parse::<f64>().ok()).map(|f| f as i64).filter(|n| *n >= 0).unwrap_or(1200)
}

// ── Values ──────────────────────────────────────────────────────────────────

#[derive(Serialize)]
struct Field {
    key: &'static str,
    label: &'static str,
    help: &'static str,
    kind: &'static str,
}

const FIELDS: &[Field] = &[
    Field { key: "book_cost", label: "Cost of one book", help: "Naira. Taken off an order before the affiliate's earning is worked out.", kind: "number" },
    Field { key: "office_rate", label: "Office cut", help: "Percent of the default price the office keeps on a storefront order.", kind: "percent" },
    Field { key: "max_markup", label: "Largest markup", help: "Naira an affiliate may add to a bundle's price (0 for no limit).", kind: "number" },
    Field { key: "office_phone", label: "Deacons phone number", help: "The office's own number. Every storefront's thank-you page says the office will call from it (never a store's own number); changes reach the stores when you publish.", kind: "text" },
    Field { key: "whatsapp_group_link", label: "WhatsApp group link", help: "Shown on every storefront; changes reach all of them when you publish.", kind: "url" },
    Field { key: "whatsapp_message", label: "WhatsApp message", help: "What a customer's chat starts with.", kind: "text" },
    Field { key: "edge_host", label: "Connection address (CNAME)", help: "What an affiliate points a domain at when we host their store, e.g. stores.deacons.com.ng. Needs a CNAME record (for www or a subdomain).", kind: "text" },
    Field { key: "edge_ip", label: "Connection IP (A record)", help: "The same, for a bare domain (no www) that can't use a CNAME: the server's public IP address.", kind: "text" },
    Field { key: "api_url", label: "Public API address", help: "Where storefronts send orders (blank: the address this server was reached on).", kind: "url" },
];

async fn current(db: &PgPool) -> Result<BTreeMap<String, Value>, ApiError> {
    let mut out = BTreeMap::new();
    for f in FIELDS {
        let v = if f.key == "book_cost" { json!(book_cost(db).await) } else { get_value(db, f.key).await.unwrap_or(Value::Null) };
        out.insert(f.key.to_string(), v);
    }
    Ok(out)
}

#[handler]
async fn get_all(depot: &mut Depot) -> Res {
    let state = app(depot).clone();
    Ok(Reply::ok(json!({ "fields": FIELDS, "values": current(&state.db).await? })))
}

fn clean(key: &str, v: &Value) -> Result<Value, ApiError> {
    let int = |lo: i64, hi: i64, what: &str| -> Result<Value, ApiError> {
        let n = v.as_i64().or_else(|| v.as_str().and_then(|s| s.trim().parse().ok())).ok_or_else(|| ApiError::bad(format!("{what} must be a whole number")))?;
        if n < lo || n > hi {
            return Err(ApiError::bad(format!("{what} must be between {lo} and {hi}")));
        }
        Ok(json!(n))
    };
    let text = |max: usize, what: &str| -> Result<Value, ApiError> {
        let s = v.as_str().unwrap_or("").trim().to_string();
        if s.chars().count() > max {
            return Err(ApiError::bad(format!("{what} is too long")));
        }
        Ok(json!(s))
    };
    match key {
        "book_cost" => int(0, 1_000_000, "the book cost"),
        "office_rate" => int(0, 100, "the office cut"),
        "max_markup" => int(0, 10_000_000, "the largest markup"),
        "whatsapp_message" => text(300, "the message"),
        "office_phone" => {
            let s = v.as_str().unwrap_or("").trim();
            if s.is_empty() {
                return Ok(json!(""));
            }
            crate::util::normalize_phone(s).map(|p| json!(p)).ok_or_else(|| ApiError::bad("the office number is a Nigerian phone number like 0703 991 7822"))
        }
        "edge_host" => {
            let s = v.as_str().unwrap_or("").trim();
            if s.is_empty() {
                return Ok(json!(""));
            }
            crate::rules::normalize_host(s).map(|h| json!(h)).ok_or_else(|| ApiError::bad("the connection address is a name like stores.deacons.com.ng"))
        }
        "edge_ip" => {
            let s = v.as_str().unwrap_or("").trim();
            if s.is_empty() {
                return Ok(json!(""));
            }
            s.parse::<std::net::IpAddr>().map(|ip| json!(ip.to_string())).map_err(|_| ApiError::bad("the connection IP is an address like 203.0.113.10"))
        }
        "whatsapp_group_link" | "api_url" => {
            let s = v.as_str().unwrap_or("").trim().to_string();
            if !s.is_empty() && !(s.starts_with("https://") || s.starts_with("http://")) {
                return Err(ApiError::bad("a link starts with https://"));
            }
            Ok(json!(s))
        }
        _ => Err(ApiError::bad(format!("there is no setting called {key}"))),
    }
}

#[handler]
async fn put_all(req: &mut Request, depot: &mut Depot) -> Res {
    let state = app(depot).clone();
    let body: BTreeMap<String, Value> = req.parse_json().await?;
    let mut cleaned = Vec::new();
    for (k, v) in &body {
        cleaned.push((k.clone(), clean(k, v)?));
    }
    let who = auth::principal(depot)?.actor();
    let mut tx = state.db.begin().await?;
    for (k, v) in &cleaned {
        if k == "book_cost" {
            sqlx::query("INSERT INTO public.configs (name, value, type) VALUES ('book_cost', $1::json, 'number') ON CONFLICT (name) DO UPDATE SET value = EXCLUDED.value").bind(v.to_string()).execute(&mut *tx).await?;
        } else {
            sqlx::query("INSERT INTO server.setting (key, value, updated_by) VALUES ($1, $2, $3) ON CONFLICT (key) DO UPDATE SET value = EXCLUDED.value, updated_at = now(), updated_by = EXCLUDED.updated_by")
                .bind(k)
                .bind(v)
                .bind(&who.name)
                .execute(&mut *tx)
                .await?;
        }
    }
    tx.commit().await?;
    audit::log(&state.db, &who, "update_settings", "setting", "", json!(cleaned.iter().cloned().collect::<BTreeMap<_, _>>())).await;
    Ok(Reply::ok(json!({ "values": current(&state.db).await? })))
}

// ── Order sources ───────────────────────────────────────────────────────────

const SOURCE_COLS: &str = "id, name, url, kind, site_url, since, active, last_pulled_at, last_error, last_count, replaced_by, retired_at, archived_at, (SELECT count(*) FROM public.orders x WHERE x.source = server.order_source.name) AS orders";

#[derive(Serialize, FromRow)]
struct SourceRow {
    id: i32,
    name: String,
    url: String,
    kind: String,
    site_url: String,
    since: chrono::NaiveDate,
    active: bool,
    last_pulled_at: Option<chrono::DateTime<chrono::Utc>>,
    last_error: String,
    last_count: i32,
    replaced_by: String,
    retired_at: Option<chrono::DateTime<chrono::Utc>>,
    archived_at: Option<chrono::DateTime<chrono::Utc>>,
    /// Orders already in, under this name: they stay whatever happens to the source.
    orders: i64,
}

#[handler]
async fn list_sources(depot: &mut Depot) -> Res {
    let state = app(depot).clone();
    let rows: Vec<SourceRow> = sqlx::query_as("SELECT id, name, url, kind, site_url, since, active, last_pulled_at, last_error, last_count, replaced_by, retired_at, archived_at, (SELECT count(*) FROM public.orders x WHERE x.source = server.order_source.name) AS orders FROM server.order_source ORDER BY lower(name)").fetch_all(&state.db).await?;
    Ok(Reply::ok(rows))
}

#[derive(Deserialize)]
struct SourceBody {
    name: String,
    url: String,
    kind: String,
    site_url: Option<String>,
    since: Option<chrono::NaiveDate>,
    active: Option<bool>,
    replaced_by: Option<String>,
}

#[handler]
async fn save_source(req: &mut Request, depot: &mut Depot) -> Res {
    let state = app(depot).clone();
    let id = req.param::<i32>("id");
    let b: SourceBody = req.parse_json().await?;
    let name = b.name.trim().to_string();
    if name.is_empty() || name.len() > 60 {
        return Err(ApiError::bad("give the source a name (60 characters at most)"));
    }
    if !(b.url.starts_with("https://") || b.url.starts_with("http://")) {
        return Err(ApiError::bad("the address starts with https://"));
    }
    if !matches!(b.kind.as_str(), "jamb_waec" | "product_table") {
        return Err(ApiError::bad("the kind is jamb_waec or product_table"));
    }
    let since = b.since.unwrap_or_else(|| chrono::NaiveDate::from_ymd_opt(2024, 12, 1).unwrap());
    let site = b.site_url.unwrap_or_default();
    // The name is stamped on every order from this site and the affiliate's source list refers to it,
    // so it can't change: that would split the history. Add a new source instead.
    if let Some(id) = id {
        let current: Option<String> = sqlx::query_scalar("SELECT name FROM server.order_source WHERE id = $1").bind(id).fetch_optional(&state.db).await?;
        match current {
            None => return Err(ApiError::not_found("that source doesn't exist")),
            Some(c) if c != name => return Err(ApiError::bad("a source's name is stamped on its orders, so it can't be changed")),
            _ => {}
        }
    }
    // Handing a source over to a storefront retires it: orders already in stay, no new ones are pulled.
    let replaced_by = b.replaced_by.unwrap_or_default().trim().to_lowercase();
    if !replaced_by.is_empty() {
        let exists: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM affiliates.site WHERE slug = $1)").bind(&replaced_by).fetch_one(&state.db).await?;
        if !exists {
            return Err(ApiError::bad("that storefront doesn't exist"));
        }
    }
    let active = b.active.unwrap_or(true) && replaced_by.is_empty();
    let row: SourceRow = match id {
        Some(id) => {
            sqlx::query_as(&format!("UPDATE server.order_source SET url=$2, kind=$3, site_url=$4, since=$5, active=$6, replaced_by=$7, retired_at = CASE WHEN $6 THEN NULL ELSE coalesce(retired_at, now()) END WHERE id=$1 RETURNING {SOURCE_COLS}"))
                .bind(id)
                .bind(b.url.trim())
                .bind(&b.kind)
                .bind(site.trim())
                .bind(since)
                .bind(active)
                .bind(&replaced_by)
                .fetch_one(&state.db)
                .await?
        }
        None => {
            sqlx::query_as(&format!("INSERT INTO server.order_source (name, url, kind, site_url, since, active, replaced_by, retired_at) VALUES ($1,$2,$3,$4,$5,$6,$7, CASE WHEN $6 THEN NULL ELSE now() END) RETURNING {SOURCE_COLS}"))
                .bind(&name)
                .bind(b.url.trim())
                .bind(&b.kind)
                .bind(site.trim())
                .bind(since)
                .bind(active)
                .bind(&replaced_by)
                .fetch_one(&state.db)
                .await
                .map_err(|e| match ApiError::from(e) {
                    ApiError::Conflict(_) => ApiError::conflict("a source with that name already exists"),
                    o => o,
                })?
        }
    };
    audit::log(&state.db, &auth::principal(depot)?.actor(), if id.is_some() { "update_source" } else { "create_source" }, "source", &row.id.to_string(), json!({ "name": row.name })).await;
    Ok(Reply::ok(row))
}

/// Archiving stops the pulling and takes the source out of the lists. Nothing is deleted: its orders stay on
/// record under its name, and its address and status history are kept so it can be restored.
#[handler]
async fn archive_source(req: &mut Request, depot: &mut Depot) -> Res {
    let state = app(depot).clone();
    let id = req.param::<i32>("id").ok_or_else(|| ApiError::bad("that isn't a valid id"))?;
    let row: Option<(String, String)> = sqlx::query_as("UPDATE server.order_source SET archived_at = coalesce(archived_at, now()), active = false, retired_at = coalesce(retired_at, now()) WHERE id = $1 RETURNING name, url").bind(id).fetch_optional(&state.db).await?;
    let (name, url) = row.ok_or_else(|| ApiError::not_found("that source doesn't exist"))?;
    audit::log(&state.db, &auth::principal(depot)?.actor(), "archive_source", "source", &id.to_string(), json!({ "name": name, "url": url })).await;
    Ok(Reply::done())
}

/// Brings an archived source back to the list. It stays paused (or replaced): editing it turns pulling on again.
#[handler]
async fn restore_source(req: &mut Request, depot: &mut Depot) -> Res {
    let state = app(depot).clone();
    let id = req.param::<i32>("id").ok_or_else(|| ApiError::bad("that isn't a valid id"))?;
    let name: Option<String> = sqlx::query_scalar("UPDATE server.order_source SET archived_at = NULL WHERE id = $1 RETURNING name").bind(id).fetch_optional(&state.db).await?;
    let name = name.ok_or_else(|| ApiError::not_found("that source doesn't exist"))?;
    audit::log(&state.db, &auth::principal(depot)?.actor(), "restore_source", "source", &id.to_string(), json!({ "name": name })).await;
    Ok(Reply::done())
}

#[handler]
async fn pull_now(req: &mut Request, depot: &mut Depot) -> Res {
    let state = app(depot).clone();
    let id = req.param::<i32>("id").ok_or_else(|| ApiError::bad("that isn't a valid id"))?;
    let result = sync::pull_by_id(&state, id).await?;
    Ok(Reply::ok(result))
}
