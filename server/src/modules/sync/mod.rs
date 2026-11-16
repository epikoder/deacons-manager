//! Pulls orders from the affiliate sites into `public.orders`. This used to be
//! done by whichever browser had the dashboard open; the server does it now,
//! on a timer, once. Two kinds of site answer differently (`jamb_waec`: the
//! older api.php pages; `product_table`: the /api/orders_v1 pages). Rows are
//! inserted once (source + their order number), so an overlapping pull never
//! touches an order the office has since confirmed, assigned or archived.

use std::time::Duration;

use regex::Regex;
use serde_json::{json, Value};
use sqlx::FromRow;
use std::sync::LazyLock;

use crate::{
    error::ApiError,
    modules::settings,
    rules,
    state::AppState,
};

#[derive(FromRow, Clone)]
struct Source {
    id: i32,
    name: String,
    url: String,
    kind: String,
    since: chrono::NaiveDate,
    last_pulled_at: Option<chrono::DateTime<chrono::Utc>>,
}

/// One order as a site reports it.
#[derive(Debug, PartialEq)]
pub struct Incoming {
    pub id: String,
    pub address: String,
    pub created_at: Option<chrono::DateTime<chrono::Utc>>,
    pub email: String,
    pub fullname: String,
    pub phone: String,
    pub state: String,
    pub item: &'static str,
    pub amount: i64,
}

/// "Jamb & Waec Science" and friends, from the site's own wording.
pub fn item_for(text: &str) -> &'static str {
    let t = text.to_lowercase();
    let (jamb, waec) = (t.contains("jamb"), t.contains("waec"));
    let track = if t.contains("science") { 0 } else if t.contains("art") { 1 } else { 2 };
    match (jamb, waec) {
        (true, true) => ["Jamb & Waec Science", "Jamb & Waec Art", "Jamb & Waec Commercial"][track],
        (true, false) => ["Jamb Science", "Jamb Art", "Jamb Commercial"][track],
        _ => ["Waec Science", "Waec Art", "Waec Commercial"][track],
    }
}

static AMOUNT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\d{1,3}(?:,\d{3})*").unwrap());

pub fn amount_in(text: &str) -> i64 {
    AMOUNT.find(text).and_then(|m| m.as_str().replace(',', "").parse().ok()).unwrap_or(0)
}

fn text(v: &Value) -> String {
    match v {
        Value::String(s) => s.trim().to_string(),
        Value::Number(n) => n.to_string(),
        _ => String::new(),
    }
}

/// A time as a site reports it. One with a zone is converted to UTC; one without ("2026-01-02 10:30:00") is read
/// as UTC, like every other order time.
fn when(v: &Value) -> Option<chrono::DateTime<chrono::Utc>> {
    let s = text(v);
    chrono::NaiveDateTime::parse_from_str(&s, "%Y-%m-%d %H:%M:%S")
        .ok()
        .map(|d| d.and_utc())
        .or_else(|| chrono::DateTime::parse_from_rfc3339(&s).ok().map(|d| d.with_timezone(&chrono::Utc)))
        .or_else(|| chrono::NaiveDate::parse_from_str(&s, "%Y-%m-%d").ok().and_then(|d| d.and_hms_opt(0, 0, 0)).map(|d| d.and_utc()))
}

fn state_of(v: &Value) -> String {
    let s = text(v);
    if s.to_lowercase().contains("cross") {
        return "Cross River".into();
    }
    rules::canonical_state(&s).map(str::to_string).unwrap_or(if s.is_empty() { "Unknown".into() } else { s })
}

pub fn parse_jamb_waec(rows: &Value) -> Vec<Incoming> {
    rows.as_array()
        .map(|a| {
            a.iter()
                .filter_map(|v| {
                    let id = text(&v["id"]);
                    if id.is_empty() {
                        return None;
                    }
                    let plan = text(&v["jamb_waec"]);
                    let (item, amount) = if plan.is_empty() { ("None", 0) } else { (item_for(&plan), amount_in(&plan)) };
                    Some(Incoming { id, address: text(&v["address"]), created_at: when(&v["created_at"]), email: text(&v["email"]), fullname: text(&v["fullname"]), phone: text(&v["phone"]), state: state_of(&v["state"]), item, amount })
                })
                .collect()
        })
        .unwrap_or_default()
}

pub fn parse_product_table(rows: &Value) -> Vec<Incoming> {
    rows.as_array()
        .map(|a| {
            a.iter()
                .filter_map(|v| {
                    let id = text(&v["id"]);
                    if id.is_empty() {
                        return None;
                    }
                    Some(Incoming {
                        id,
                        address: text(&v["address"]),
                        created_at: when(&v["created_at"]),
                        email: text(&v["email"]),
                        fullname: text(&v["full_name"]),
                        phone: text(&v["phone"]),
                        state: state_of(&v["state"]),
                        item: item_for(&text(&v["product_name"])),
                        amount: v["amount"].as_i64().or_else(|| v["amount"].as_str().map(amount_in)).unwrap_or(0),
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

const PAGE: usize = 50;
const MAX_PAGES: usize = 200;

async fn fetch(state: &AppState, src: &Source, start: chrono::NaiveDate) -> Result<Vec<Incoming>, ApiError> {
    let mut out = Vec::new();
    let get = |url: String| async move {
        let r = state.http.get(&url).send().await.map_err(|e| ApiError::bad(format!("couldn't reach the site: {e}")))?;
        if !r.status().is_success() {
            return Err(ApiError::bad(format!("the site answered {}", r.status())));
        }
        r.json::<Value>().await.map_err(|e| ApiError::bad(format!("the site's answer couldn't be read: {e}")))
    };
    let sep = if src.url.contains('?') { '&' } else { '?' };
    if src.kind == "jamb_waec" {
        for page in 0..MAX_PAGES {
            let body = get(format!("{}{sep}start_date={start}&limit={PAGE}&offset={}", src.url, page * PAGE)).await?;
            let rows = parse_jamb_waec(&body);
            let n = body.as_array().map(|a| a.len()).unwrap_or(0);
            out.extend(rows);
            if n < PAGE {
                break;
            }
        }
    } else {
        let mut next = Some(format!("{}{sep}start_date={start}&limit={PAGE}&offset=0", src.url));
        let mut pages = 0;
        while let Some(url) = next.take() {
            pages += 1;
            if pages > MAX_PAGES {
                break;
            }
            let body = get(url).await?;
            if body["status"] == "failed" {
                return Err(ApiError::bad(body["$meta"]["message"].as_str().unwrap_or("the site reported an error").to_string()));
            }
            out.extend(parse_product_table(&body["data"]["data"]));
            next = body["data"]["pagination"]["next"].as_str().filter(|s| !s.is_empty()).map(str::to_string);
        }
    }
    Ok(out)
}

async fn save(state: &AppState, source: &str, orders: &[Incoming]) -> Result<u64, ApiError> {
    let rate = settings::get_i64(&state.db, "office_rate", 10).await;
    let mut inserted = 0;
    let mut tx = state.db.begin().await?;
    for o in orders {
        let n = sqlx::query(
            "INSERT INTO public.orders (id, source, email, fullname, phone, item, order_amount, address, state, delivery_status, office_charge, created_at)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,'pending',$10, coalesce($11, now())) ON CONFLICT (source, id) DO NOTHING",
        )
        .bind(&o.id)
        .bind(source)
        .bind(&o.email)
        .bind(&o.fullname)
        .bind(&o.phone)
        .bind(o.item)
        .bind(o.amount as i32)
        .bind(&o.address)
        .bind(&o.state)
        .bind(rules::office_charge(o.amount, rate) as i32)
        .bind(o.created_at)
        .execute(&mut *tx)
        .await?
        .rows_affected();
        inserted += n;
    }
    tx.commit().await?;
    Ok(inserted)
}

async fn pull(state: &AppState, src: &Source) -> Result<Value, ApiError> {
    // A day of overlap, so nothing placed around the last pull is missed.
    let start = src.last_pulled_at.map(|t| t.date_naive() - chrono::Days::new(1)).unwrap_or(src.since).max(src.since);
    let result = async {
        let orders = fetch(state, src, start).await?;
        let fetched = orders.len();
        let inserted = save(state, &src.name, &orders).await?;
        Ok::<_, ApiError>(json!({ "fetched": fetched, "inserted": inserted }))
    }
    .await;
    match &result {
        Ok(v) => {
            sqlx::query("UPDATE server.order_source SET last_pulled_at = now(), last_error = '', last_count = $2 WHERE id = $1").bind(src.id).bind(v["inserted"].as_i64().unwrap_or(0) as i32).execute(&state.db).await?;
        }
        Err(e) => {
            sqlx::query("UPDATE server.order_source SET last_error = $2 WHERE id = $1").bind(src.id).bind(e.to_string().chars().take(300).collect::<String>()).execute(&state.db).await?;
        }
    }
    result
}

pub async fn pull_by_id(state: &AppState, id: i32) -> Result<Value, ApiError> {
    let src: Source = sqlx::query_as("SELECT id, name, url, kind, since, last_pulled_at FROM server.order_source WHERE id = $1").bind(id).fetch_optional(&state.db).await?.ok_or_else(|| ApiError::not_found("that source doesn't exist"))?;
    pull(state, &src).await
}

/// The background job: every source, every `sync_interval_secs`.
pub async fn run(state: AppState) {
    let every = Duration::from_secs(state.cfg.sync_interval_secs.max(30));
    tracing::info!(secs = every.as_secs(), "pulling orders from the affiliate sites");
    loop {
        match sqlx::query_as::<_, Source>("SELECT id, name, url, kind, since, last_pulled_at FROM server.order_source WHERE active ORDER BY id").fetch_all(&state.db).await {
            Ok(sources) => {
                for s in sources {
                    if let Err(e) = pull(&state, &s).await {
                        tracing::warn!(source = %s.name, error = %e, "pull failed");
                    }
                }
            }
            Err(e) => tracing::error!(error = ?e, "couldn't list the order sources"),
        }
        tokio::time::sleep(every).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn items() {
        assert_eq!(item_for("jamb science 15,000"), "Jamb Science");
        assert_eq!(item_for("Jamb & Waec Art"), "Jamb & Waec Art");
        assert_eq!(item_for("waec commercial"), "Waec Commercial");
        assert_eq!(item_for("something else"), "Waec Commercial");
    }

    #[test]
    fn amounts() {
        assert_eq!(amount_in("jamb science N15,000 only"), 15000);
        assert_eq!(amount_in("no money"), 0);
    }

    #[test]
    fn jamb_waec_rows() {
        let rows = json!([{ "id": 7, "address": "1 Road", "created_at": "2026-01-02 10:30:00", "email": "a@b.co", "fullname": "Ada", "phone": "0803", "state": "cross river", "jamb_waec": "jamb science 15,000" }, { "id": "", "state": "x" }]);
        let out = parse_jamb_waec(&rows);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].id, "7");
        assert_eq!(out[0].state, "Cross River");
        assert_eq!(out[0].item, "Jamb Science");
        assert_eq!(out[0].amount, 15000);
        assert!(out[0].created_at.is_some());
    }

    #[test]
    fn product_rows() {
        let rows = json!([{ "id": 9, "full_name": "Obi", "state": "Lagos State", "product_name": "jamb & waec art", "amount": 30000, "created_at": "2026-02-01T08:00:00Z" }]);
        let out = parse_product_table(&rows);
        assert_eq!(out[0].item, "Jamb & Waec Art");
        assert_eq!(out[0].state, "Lagos");
        assert_eq!(out[0].amount, 30000);
    }
}
