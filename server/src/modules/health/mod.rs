//! How the affiliates' websites are doing. The server visits each address on a
//! timer (an affiliate's domains, and the site each order source is pulled
//! from), records whether it answered, how fast, and whether the storefront
//! stub is on the page; storefront pages also count their own loads. Put
//! together with orders, that gives each site a status and a few numbers.

use std::time::{Duration, Instant};

use serde::Serialize;
use serde_json::{json, Value};
use sqlx::PgPool;
use uuid::Uuid;

use crate::{error::ApiError, state::AppState};

/// A page that answers slower than this is reported as slow.
const SLOW_MS: i32 = 3000;
/// What a page that shows the store contains: the pasted snippet, or the cPanel loader's own copy.
const LOADER_MARKS: [&str; 2] = ["affiliates/v1/loader.js", "p50-store/v1/loader.js"];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Health {
    /// Reachable, the storefront is on the page, and it answers quickly.
    Live,
    Slow,
    /// Reachable, but the page doesn't carry the storefront stub.
    StubMissing,
    /// Some addresses answer and some don't.
    Degraded,
    Down,
    Unchecked,
    NoAddress,
    Disabled,
}

/// One address's latest check: ok, latency, whether the stub was found.
pub type Seen = Option<(bool, Option<i32>, Option<bool>)>;

pub fn classify(disabled: bool, domains: &[Seen]) -> Health {
    if disabled {
        return Health::Disabled;
    }
    if domains.is_empty() {
        return Health::NoAddress;
    }
    let checked: Vec<_> = domains.iter().flatten().collect();
    if checked.is_empty() {
        return Health::Unchecked;
    }
    let up = checked.iter().filter(|c| c.0).count();
    if up == 0 {
        return Health::Down;
    }
    if up < checked.len() {
        return Health::Degraded;
    }
    if checked.iter().any(|c| c.2 == Some(false)) {
        return Health::StubMissing;
    }
    if checked.iter().any(|c| c.1.unwrap_or(0) > SLOW_MS) {
        return Health::Slow;
    }
    Health::Live
}

pub struct Probe {
    pub ok: bool,
    pub status: Option<i32>,
    pub latency_ms: i32,
    pub embed: Option<bool>,
    pub error: String,
}

/// Visits `url` once. `look_for_stub` also reads the page for the storefront loader.
pub async fn probe(state: &AppState, url: &str, look_for_stub: bool) -> Probe {
    let started = Instant::now();
    let res = state.http.get(url).timeout(Duration::from_secs(12)).header("user-agent", "DeaconsSiteCheck/1.0").send().await;
    let latency_ms = started.elapsed().as_millis().min(i32::MAX as u128) as i32;
    match res {
        Err(e) => {
            let why = if e.is_timeout() { "took too long to answer".to_string() } else if e.is_connect() { "couldn't connect (is the site up, and is its certificate valid?)".to_string() } else { "couldn't be reached".to_string() };
            Probe { ok: false, status: None, latency_ms, embed: None, error: why }
        }
        Ok(r) => {
            let code = r.status();
            let ok = code.as_u16() < 400;
            let embed = if look_for_stub && ok {
                match r.bytes().await {
                    Ok(b) => {
                        let page = String::from_utf8_lossy(&b[..b.len().min(1_000_000)]);
                        Some(LOADER_MARKS.iter().any(|m| page.contains(m)))
                    },
                    Err(_) => None,
                }
            } else {
                None
            };
            Probe { ok, status: Some(code.as_u16() as i32), latency_ms, embed, error: if ok { String::new() } else { format!("answered {}", code.as_u16()) } }
        }
    }
}

async fn record(db: &PgPool, target: &str, kind: &str, affiliate: Option<Uuid>, source: Option<i32>, p: &Probe) -> Result<(), ApiError> {
    let before: Option<(bool, i32)> = sqlx::query_as("SELECT ok, fail_streak FROM server.health WHERE kind = $1 AND target = $2").bind(kind).bind(target).fetch_optional(db).await?;
    sqlx::query(
        "INSERT INTO server.health (target, kind, affiliate_id, source_id, ok, http_status, latency_ms, embed_found, error, fail_streak, checked_at)
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9, CASE WHEN $5 THEN 0 ELSE 1 END, now())
         ON CONFLICT (kind, target) DO UPDATE SET ok = EXCLUDED.ok, http_status = EXCLUDED.http_status, latency_ms = EXCLUDED.latency_ms, embed_found = EXCLUDED.embed_found, error = EXCLUDED.error,
            affiliate_id = EXCLUDED.affiliate_id, source_id = EXCLUDED.source_id, checked_at = now(),
            fail_streak = CASE WHEN EXCLUDED.ok THEN 0 ELSE server.health.fail_streak + 1 END",
    )
    .bind(target)
    .bind(kind)
    .bind(affiliate)
    .bind(source)
    .bind(p.ok)
    .bind(p.status)
    .bind(p.latency_ms)
    .bind(p.embed)
    .bind(&p.error)
    .execute(db)
    .await?;
    sqlx::query("INSERT INTO server.health_log (target, kind, ok, http_status, latency_ms) VALUES ($1,$2,$3,$4,$5)").bind(target).bind(kind).bind(p.ok).bind(p.status).bind(p.latency_ms).execute(db).await?;
    // A storefront's address going down (two checks in a row, so one blip isn't logged) or coming back.
    if let (Some(aff), Some((was_ok, streak))) = (affiliate, before) {
        let went_down = !p.ok && was_ok == p.ok && streak == 1;
        let came_back = p.ok && !was_ok && streak >= 2;
        if went_down || came_back {
            let slug = crate::audit::slug_of(db, aff).await;
            crate::audit::log(db, &crate::audit::Actor::system("website check"), if came_back { "website_up" } else { "website_down" }, "storefront", &aff.to_string(), serde_json::json!({ "slug": slug, "address": target, "error": p.error })).await;
        }
    }
    Ok(())
}

/// Checks one storefront's addresses.
pub async fn check_site(state: &AppState, affiliate: Uuid) -> Result<usize, ApiError> {
    let hosts: Vec<(String, String)> = sqlx::query_as("SELECT host, mode FROM affiliates.domain WHERE affiliate_id = $1 ORDER BY host").bind(affiliate).fetch_all(&state.db).await?;
    for (h, mode) in &hosts {
        let url = format!("https://{h}");
        // A page that only connects its order form carries no storefront snippet, so it is only checked for answering.
        let p = probe(state, &url, mode != "form").await;
        record(&state.db, &url, "domain", Some(affiliate), None, &p).await?;
    }
    Ok(hosts.len())
}

pub async fn check_source(state: &AppState, id: i32) -> Result<(), ApiError> {
    let url: Option<String> = sqlx::query_scalar("SELECT site_url FROM server.order_source WHERE id = $1").bind(id).fetch_optional(&state.db).await?;
    let Some(url) = url.filter(|u| !u.is_empty()) else {
        return Ok(());
    };
    let p = probe(state, &url, false).await;
    record(&state.db, &url, "source", None, Some(id), &p).await
}

/// Every storefront address and every order source's site.
pub async fn check_all(state: &AppState) -> Result<usize, ApiError> {
    // Addresses that were removed no longer count.
    sqlx::query("DELETE FROM server.health h WHERE h.kind = 'domain' AND NOT EXISTS (SELECT 1 FROM affiliates.domain d WHERE 'https://' || d.host = h.target AND d.affiliate_id = h.affiliate_id)").execute(&state.db).await?;
    sqlx::query("DELETE FROM server.health_log WHERE at < now() - interval '45 days'").execute(&state.db).await?;
    let sites: Vec<Uuid> = sqlx::query_scalar("SELECT DISTINCT affiliate_id FROM affiliates.domain").fetch_all(&state.db).await?;
    let mut n = 0;
    for s in sites {
        n += check_site(state, s).await?;
    }
    let sources: Vec<i32> = sqlx::query_scalar("SELECT id FROM server.order_source WHERE active AND site_url <> ''").fetch_all(&state.db).await?;
    for s in sources {
        check_source(state, s).await?;
        n += 1;
    }
    Ok(n)
}

/// The background job.
pub async fn run(state: AppState) {
    let every = Duration::from_secs(state.cfg.health_interval_secs.max(60));
    tracing::info!(secs = every.as_secs(), "checking the affiliates' websites");
    // Let the server settle before the first round.
    tokio::time::sleep(Duration::from_secs(20)).await;
    loop {
        if let Err(e) = check_all(&state).await {
            tracing::warn!(error = %e, "site check round failed");
        }
        tokio::time::sleep(every).await;
    }
}

/// Counts one page load of a storefront.
pub async fn count_view(db: &PgPool, slug: &str) -> Result<(), ApiError> {
    sqlx::query(
        "INSERT INTO affiliates.site_day (affiliate_id, day, views) SELECT affiliate_id, (now() AT TIME ZONE 'Africa/Lagos')::date, 1 FROM affiliates.site WHERE slug = $1 AND status = 'active'
         ON CONFLICT (affiliate_id, day) DO UPDATE SET views = affiliates.site_day.views + 1",
    )
    .bind(slug)
    .execute(db)
    .await?;
    Ok(())
}

/// Sites that need a look: an address that is down or the stub missing.
pub async fn problems(db: &PgPool) -> Result<i64, ApiError> {
    Ok(sqlx::query_scalar("SELECT count(*) FROM server.health WHERE (NOT ok OR (kind = 'domain' AND embed_found = false)) AND (source_id IS NULL OR source_id NOT IN (SELECT id FROM server.order_source WHERE archived_at IS NOT NULL))").fetch_one(db).await?)
}

async fn json_list(db: &PgPool, sql: &str, days: i32, only: Option<Uuid>) -> Result<Vec<Value>, ApiError> {
    let v: Value = sqlx::query_scalar(&format!("SELECT coalesce(json_agg(t), '[]'::json)::jsonb FROM ({sql}) t")).bind(days).bind(only).fetch_one(db).await?;
    Ok(v.as_array().cloned().unwrap_or_default())
}

const UPTIME: &str = "(SELECT round(100.0 * count(*) FILTER (WHERE l.ok) / NULLIF(count(*), 0), 1)::float8 FROM server.health_log l WHERE l.target = h.target AND l.kind = h.kind AND l.at > now() - interval '30 days')";

/// Each storefront with its addresses, status, views and orders over `days`.
pub async fn sites(db: &PgPool, days: i32, only: Option<Uuid>) -> Result<Vec<Value>, ApiError> {
    let rows = json_list(
        db,
        "SELECT s.affiliate_id, s.slug, a.fullname AS name, s.status,
            coalesce((SELECT sum(d.views) FROM affiliates.site_day d WHERE d.affiliate_id = s.affiliate_id AND d.day > (now() AT TIME ZONE 'Africa/Lagos')::date - $1), 0)::bigint AS views,
            (SELECT count(*) FROM public.orders o WHERE o.source = s.slug AND o.archived_on IS NULL AND (o.created_at AT TIME ZONE 'Africa/Lagos')::date > (now() AT TIME ZONE 'Africa/Lagos')::date - $1)::bigint AS orders,
            (SELECT count(*) FROM public.orders o WHERE o.source = s.slug AND o.archived_on IS NULL AND o.delivery_status = 'delivered' AND (o.created_at AT TIME ZONE 'Africa/Lagos')::date > (now() AT TIME ZONE 'Africa/Lagos')::date - $1)::bigint AS delivered,
            (SELECT max(o.created_at) FROM public.orders o WHERE o.source = s.slug) AS last_order_at,
            (SELECT max(d.day) FROM affiliates.site_day d WHERE d.affiliate_id = s.affiliate_id) AS last_view_day,
            p.published_at
         FROM affiliates.site s JOIN public.affiliates a ON a.id = s.affiliate_id LEFT JOIN affiliates.snapshot p ON p.affiliate_id = s.affiliate_id
         WHERE ($2::uuid IS NULL OR s.affiliate_id = $2) ORDER BY lower(a.fullname)",
        days,
        only,
    )
    .await?;
    let domains = json_list(
        db,
        &format!(
            "SELECT d.affiliate_id, d.host, h.ok, h.http_status, h.latency_ms, h.embed_found, h.error, coalesce(h.fail_streak, 0) AS fail_streak, h.checked_at, {UPTIME} AS uptime
             FROM affiliates.domain d LEFT JOIN server.health h ON h.target = 'https://' || d.host AND h.kind = 'domain' WHERE $1::int IS NOT NULL AND ($2::uuid IS NULL OR d.affiliate_id = $2) ORDER BY d.host"
        ),
        days,
        only,
    )
    .await?;
    Ok(rows
        .into_iter()
        .map(|mut s| {
            let id = s["affiliate_id"].clone();
            let mine: Vec<Value> = domains.iter().filter(|d| d["affiliate_id"] == id).cloned().collect();
            let seen: Vec<Seen> = mine.iter().map(|d| d["ok"].as_bool().map(|ok| (ok, d["latency_ms"].as_i64().map(|n| n as i32), d["embed_found"].as_bool()))).collect();
            let health = classify(s["status"] == "disabled", &seen);
            let (views, orders) = (s["views"].as_i64().unwrap_or(0), s["orders"].as_i64().unwrap_or(0));
            s["conversion"] = if views > 0 { json!((orders as f64 / views as f64 * 1000.0).round() / 10.0) } else { Value::Null };
            s["health"] = json!(health);
            s["domains"] = json!(mine);
            s
        })
        .collect())
}

/// Each order source's website: is it up, when was it last pulled, how many orders came.
pub async fn sources(db: &PgPool, days: i32) -> Result<Vec<Value>, ApiError> {
    json_list(
        db,
        &format!(
            "SELECT o.id, o.name, o.site_url, o.active, o.last_pulled_at, o.last_error, h.ok, h.http_status, h.latency_ms, h.error, coalesce(h.fail_streak, 0) AS fail_streak, h.checked_at, {UPTIME} AS uptime,
                (SELECT count(*) FROM public.orders x WHERE x.source = o.name AND x.archived_on IS NULL AND (x.created_at AT TIME ZONE 'Africa/Lagos')::date > (now() AT TIME ZONE 'Africa/Lagos')::date - $1)::bigint AS orders,
                (SELECT max(x.created_at) FROM public.orders x WHERE x.source = o.name) AS last_order_at
             FROM server.order_source o LEFT JOIN server.health h ON h.source_id = o.id WHERE $2::uuid IS NULL AND o.archived_at IS NULL ORDER BY lower(o.name)"
        ),
        days,
        None,
    )
    .await
}

/// Views and orders for each of the last `days` days, for one storefront.
pub async fn daily(db: &PgPool, affiliate: Uuid, days: i32) -> Result<Value, ApiError> {
    Ok(sqlx::query_scalar(
        "SELECT coalesce(json_agg(t ORDER BY t.day), '[]'::json)::jsonb FROM (
           SELECT to_char(g.day, 'YYYY-MM-DD') AS day, coalesce(max(v.views), 0) AS views, count(o._id) AS orders
           FROM generate_series((now() AT TIME ZONE 'Africa/Lagos')::date - ($2 - 1), (now() AT TIME ZONE 'Africa/Lagos')::date, '1 day') g(day)
           LEFT JOIN affiliates.site_day v ON v.affiliate_id = $1 AND v.day = g.day::date
           LEFT JOIN public.orders o ON o.source = (SELECT slug FROM affiliates.site WHERE affiliate_id = $1) AND (o.created_at AT TIME ZONE 'Africa/Lagos')::date = g.day::date AND o.archived_on IS NULL
           GROUP BY g.day) t",
    )
    .bind(affiliate)
    .bind(days)
    .fetch_one(db)
    .await?)
}

/// What the performance page shows: every storefront, every order source, and the headline counts.
pub async fn overview(db: &PgPool, days: i32) -> Result<Value, ApiError> {
    let s = sites(db, days, None).await?;
    let src = sources(db, days).await?;
    let count = |h: &str| s.iter().filter(|x| x["health"] == h).count();
    let down_sources = src.iter().filter(|x| x["ok"] == json!(false)).count();
    let views: i64 = s.iter().map(|x| x["views"].as_i64().unwrap_or(0)).sum();
    let orders: i64 = s.iter().map(|x| x["orders"].as_i64().unwrap_or(0)).sum();
    Ok(json!({
        "days": days,
        "sites": s,
        "sources": src,
        "totals": { "live": count("live"), "slow": count("slow"), "stub_missing": count("stub_missing"), "degraded": count("degraded"), "down": count("down"), "unchecked": count("unchecked"), "sources_down": down_sources, "views": views, "orders": orders },
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn statuses() {
        let live: Seen = Some((true, Some(400), Some(true)));
        assert_eq!(classify(false, &[]), Health::NoAddress);
        assert_eq!(classify(true, &[live]), Health::Disabled);
        assert_eq!(classify(false, &[None]), Health::Unchecked);
        assert_eq!(classify(false, &[live]), Health::Live);
        assert_eq!(classify(false, &[Some((false, None, None))]), Health::Down);
        assert_eq!(classify(false, &[live, Some((false, None, None))]), Health::Degraded);
        assert_eq!(classify(false, &[Some((true, Some(500), Some(false)))]), Health::StubMissing);
        assert_eq!(classify(false, &[Some((true, Some(5000), Some(true)))]), Health::Slow);
        assert_eq!(classify(false, &[live, None]), Health::Live, "an unchecked address doesn't count against the rest");
    }
}
