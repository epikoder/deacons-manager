//! What a signed-in affiliate can see and do: their own orders and earnings,
//! and their storefront (phone, look, markups). Saving a change publishes it.

use std::collections::BTreeMap;

use salvo::prelude::*;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sqlx::FromRow;
use uuid::Uuid;

use crate::{
    audit, auth,
    error::{ApiError, Reply, Res},
    modules::{
        affiliates::figures,
        exports, health,
        storefront::publish,
    },
    state::{app, AppState},
    util::paging,
};

pub fn router() -> Router {
    Router::new()
        .push(Router::with_path("summary").get(summary))
        .push(Router::with_path("orders").get(list_orders))
        .push(Router::with_path("site").get(show_site).put(update_site))
        .push(Router::with_path("site/prices").put(set_prices))
        .push(Router::with_path("site/publish").post(publish_now))
        .push(Router::with_path("site/performance").get(my_performance))
        .push(Router::with_path("site/check").post(check_mine))
        .push(Router::with_path("site/domains/status").get(domain_status))
        .push(Router::with_path("themes").get(themes))
        .push(Router::with_path("site/preview").get(preview))
        .push(Router::with_path("export/orders.csv").get(export_orders))
}

#[handler]
async fn summary(depot: &mut Depot) -> Res {
    let state = app(depot).clone();
    let me = auth::affiliate(depot)?.clone();
    let figures = figures(&state.db, &me.sources).await?;
    let site: Option<(String, String)> = sqlx::query_as("SELECT slug, status FROM affiliates.site WHERE affiliate_id = $1").bind(me.affiliate_id).fetch_optional(&state.db).await?;
    Ok(Reply::ok(json!({ "me": me, "figures": figures, "site": site.map(|(slug, status)| json!({ "slug": slug, "status": status })) })))
}

/// An order as its affiliate sees it: the customer, the money, and where it is.
#[derive(Serialize, FromRow)]
struct AffOrder {
    id: Uuid,
    number: String,
    source: String,
    fullname: Option<String>,
    phone: Option<String>,
    state: String,
    item: String,
    order_amount: i32,
    delivery_status: Option<String>,
    confirmed_on: Option<chrono::DateTime<chrono::Utc>>,
    delivered_on: Option<chrono::DateTime<chrono::Utc>>,
    created_at: Option<chrono::DateTime<chrono::Utc>>,
    earning: Option<i64>,
}

const SELECT: &str = "SELECT o._id AS id, o.id AS number, o.source, o.fullname, o.phone, o.state, o.item, o.order_amount, coalesce(o.delivery_status, 'pending') AS delivery_status, o.confirmed_on, o.delivered_on, o.created_at,
    CASE WHEN o.delivery_status = 'delivered' THEN public.affiliate_order_earning(o.order_amount, o.books, o.office_charge, o.delivery_cost)::bigint END AS earning FROM public.orders o";
const FILTER: &str = " WHERE o.source ILIKE ANY ($1) AND o.archived_on IS NULL AND ($2 = '' OR coalesce(o.delivery_status, 'pending') = $2) AND ($3 = '' OR o.fullname ILIKE '%' || $3 || '%' OR o.id = $3) AND ($4 = '' OR o.state = $4)";

#[handler]
async fn list_orders(req: &mut Request, depot: &mut Depot) -> Res {
    let state = app(depot).clone();
    let me = auth::affiliate(depot)?.clone();
    let (page, per, offset) = paging(req.query("page"), req.query("per_page"));
    let status = req.query::<String>("status").unwrap_or_default();
    let q = req.query::<String>("q").unwrap_or_default();
    let st = req.query::<String>("state").unwrap_or_default();
    let (total,): (i64,) = sqlx::query_as(&format!("SELECT count(*) FROM public.orders o{FILTER}")).bind(&me.sources).bind(&status).bind(q.trim()).bind(&st).fetch_one(&state.db).await?;
    let rows: Vec<AffOrder> = sqlx::query_as(&format!("{SELECT}{FILTER} ORDER BY o.created_at DESC, o._id LIMIT $5 OFFSET $6")).bind(&me.sources).bind(&status).bind(q.trim()).bind(&st).bind(per).bind(offset).fetch_all(&state.db).await?;
    Ok(Reply::ok(json!({ "rows": rows, "total": total, "page": page, "per_page": per })))
}

#[handler]
async fn export_orders(depot: &mut Depot) -> Res {
    let state = app(depot).clone();
    let me = auth::affiliate(depot)?.clone();
    let rows: Vec<AffOrder> = sqlx::query_as(&format!("{SELECT}{FILTER} ORDER BY o.created_at DESC LIMIT 50000")).bind(&me.sources).bind("").bind("").bind("").fetch_all(&state.db).await?;
    let data = rows
        .into_iter()
        .map(|o| {
            vec![
                o.source,
                o.number,
                exports::stamp(o.created_at),
                o.fullname.unwrap_or_default(),
                o.phone.unwrap_or_default(),
                o.state,
                o.item,
                o.order_amount.to_string(),
                o.delivery_status.unwrap_or_default(),
                exports::stamp(o.delivered_on),
                o.earning.map(|e| e.to_string()).unwrap_or_default(),
            ]
        })
        .collect();
    let bytes = exports::to_csv(&["Source", "Order", "Placed", "Customer", "Phone", "State", "Item", "Amount", "Status", "Delivered", "Earned"], data)?;
    audit::log(&state.db, &auth::principal(depot)?.actor(), "export", "export", "my-orders", json!({})).await;
    Ok(Reply::csv(format!("my-orders-{}.csv", exports::today()), bytes))
}

#[handler]
async fn themes(depot: &mut Depot) -> Res {
    let state = app(depot).clone();
    Ok(Reply::ok(super::storefront::all_themes(&state.db).await?))
}

/// The store as its page would be built right now, for previews.
#[handler]
async fn preview(req: &mut Request, depot: &mut Depot) -> Res {
    let state = app(depot).clone();
    let site = my_site(&state, depot).await?;
    let api = publish::api_address(&state, req).await;
    let mut snap = publish::build_snapshot(&state, &site, &api).await?;
    snap.order_url = String::new();
    snap.hit_url = String::new();
    snap.vars.insert("assets_url".into(), format!("{api}/public/assets/"));
    Ok(Reply::ok(snap))
}

async fn my_site(state: &AppState, depot: &Depot) -> Result<publish::SiteRow, ApiError> {
    let me = auth::affiliate(depot)?;
    publish::site_by_id(&state.db, me.affiliate_id).await.map_err(|_| ApiError::not_found("you don't have a storefront yet; ask the office to set one up"))
}

async fn view(state: &AppState, req: &Request, site: &publish::SiteRow) -> Result<Value, ApiError> {
    let id = site.affiliate_id;
    let domain_rows: Vec<(String, String)> = sqlx::query_as("SELECT host, mode FROM affiliates.domain WHERE affiliate_id = $1 ORDER BY host").bind(id).fetch_all(&state.db).await?;
    let domains: Vec<String> = domain_rows.iter().map(|(h, _)| h.clone()).collect();
    let modes: serde_json::Map<String, Value> = domain_rows.into_iter().map(|(h, m)| (h, json!(m))).collect();
    let prices: Vec<Value> = publish::prices(&state.db, id).await?.into_iter().map(|p| json!({ "product_id": p.product_id, "code": p.code, "name": p.name, "books": p.books, "default": p.default, "markup": p.markup, "price": p.price })).collect();
    let published: Option<chrono::DateTime<chrono::Utc>> = sqlx::query_scalar("SELECT published_at FROM affiliates.snapshot WHERE affiliate_id = $1").bind(id).fetch_optional(&state.db).await?;
    let api = publish::api_address(&state, req).await;
    let pending = publish::pending(state, id, &api).await.unwrap_or(true);
    let snap = publish::build_snapshot(state, site, &api).await?;
    Ok(json!({
        "slug": site.slug, "name": site.name, "status": site.status, "phone": site.phone, "theme_id": site.theme_id, "pixel_id": site.pixel_id,
        "profile": { "display_name": site.display_name, "phone": site.site_phone, "whatsapp_phone": site.whatsapp_phone, "whatsapp_message": site.whatsapp_message, "email": site.email, "address": site.address, "tagline": site.tagline, "about": site.about, "links": site.links },
        "vars": snap.vars, "theme": snap.theme.key,
        "domains": domains, "domain_modes": modes, "edge": crate::edge::edge_info(state).await, "prices": prices, "published_at": published, "pending": pending, "embed": publish::embed_snippet(state, &site.slug, site.shown_phone()),
        "url": state.storage.public_url(&format!("{}{}.json", publish::SITES, site.slug)),
    }))
}

#[handler]
async fn show_site(req: &mut Request, depot: &mut Depot) -> Res {
    let state = app(depot).clone();
    let site = my_site(&state, depot).await?;
    Ok(Reply::ok(view(&state, req, &site).await?))
}

/// Publishes after a change; if the bucket can't be reached the change is
/// still saved and the dashboard says it isn't live yet.
async fn publish_after(state: &AppState, req: &Request, id: Uuid) -> Value {
    let api = publish::api_address(&state, req).await;
    let r = async {
        publish::publish_assets(state).await?;
        publish::publish_site(state, id, &api, false).await
    }
    .await;
    match r {
        Ok(p) => json!({ "published": true, "changed": p.changed }),
        Err(e) => json!({ "published": false, "message": e.to_string() }),
    }
}

#[derive(Deserialize)]
struct SiteBody {
    theme_id: Option<i32>,
    pixel_id: Option<String>,
    #[serde(flatten)]
    profile: super::storefront::profile::ProfileBody,
}

#[handler]
async fn update_site(req: &mut Request, depot: &mut Depot) -> Res {
    let state = app(depot).clone();
    let site = my_site(&state, depot).await?;
    let b: SiteBody = req.parse_json().await?;
    let px = match b.pixel_id.as_deref().map(str::trim) {
        Some(p) if !p.is_empty() && !(p.len() <= 20 && p.chars().all(|c| c.is_ascii_digit())) => return Err(ApiError::bad("a pixel id is digits only")),
        Some(p) => Some(p.to_string()),
        None => None,
    };
    if let Some(t) = b.theme_id {
        let ok: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM affiliates.theme WHERE id = $1)").bind(t).fetch_one(&state.db).await?;
        if !ok {
            return Err(ApiError::bad("that theme doesn't exist"));
        }
    }
    super::storefront::profile::save(&state.db, site.affiliate_id, &b.profile).await?;
    sqlx::query("UPDATE affiliates.site SET theme_id = coalesce($2, theme_id), pixel_id = coalesce($3, pixel_id), updated_at = now() WHERE affiliate_id = $1").bind(site.affiliate_id).bind(b.theme_id).bind(px).execute(&state.db).await?;
    let published = publish_after(&state, req, site.affiliate_id).await;
    let detail = json!({ "slug": site.slug, "theme": b.theme_id, "pixel_id": b.pixel_id, "details": audit::compact(serde_json::to_value(&b.profile).unwrap_or_default()), "published": published["published"] });
    audit::log(&state.db, &auth::principal(depot)?.actor(), "update_my_storefront", "storefront", &site.affiliate_id.to_string(), audit::compact(detail)).await;
    let site = my_site(&state, depot).await?;
    Ok(Reply::ok(json!({ "site": view(&state, req, &site).await?, "publish": published })))
}

#[derive(Deserialize)]
struct PricesBody {
    markups: BTreeMap<i32, i64>,
}

#[handler]
async fn set_prices(req: &mut Request, depot: &mut Depot) -> Res {
    let state = app(depot).clone();
    let site = my_site(&state, depot).await?;
    let b: PricesBody = req.parse_json().await?;
    publish::set_markups(&state.db, site.affiliate_id, &b.markups).await?;
    let published = publish_after(&state, req, site.affiliate_id).await;
    audit::log(&state.db, &auth::principal(depot)?.actor(), "set_my_markups", "storefront", &site.affiliate_id.to_string(), json!({ "slug": site.slug, "markups": b.markups, "published": published["published"] })).await;
    Ok(Reply::ok(json!({ "site": view(&state, req, &site).await?, "publish": published })))
}

#[handler]
async fn publish_now(req: &mut Request, depot: &mut Depot) -> Res {
    let state = app(depot).clone();
    let site = my_site(&state, depot).await?;
    let api = publish::api_address(&state, req).await;
    publish::publish_assets(&state).await?;
    let r = publish::publish_site(&state, site.affiliate_id, &api, true).await?;
    audit::log(&state.db, &auth::principal(depot)?.actor(), "publish_my_storefront", "storefront", &site.affiliate_id.to_string(), json!({ "slug": site.slug, "changed": r.changed })).await;
    Ok(Reply::ok(r))
}

#[handler]
async fn my_performance(req: &mut Request, depot: &mut Depot) -> Res {
    let state = app(depot).clone();
    let me = auth::affiliate(depot)?.clone();
    let days = req.query::<i32>("days").filter(|d| (1..=365).contains(d)).unwrap_or(30);
    let site = health::sites(&state.db, days, Some(me.affiliate_id)).await?.into_iter().next().ok_or_else(|| ApiError::not_found("you don't have a storefront yet"))?;
    Ok(Reply::ok(json!({ "site": site, "daily": health::daily(&state.db, me.affiliate_id, days).await?, "days": days })))
}

#[handler]
async fn domain_status(depot: &mut Depot) -> Res {
    let state = app(depot).clone();
    let me = auth::affiliate(depot)?.clone();
    Ok(Reply::ok(json!({ "domains": super::storefront::domain_rows(&state, me.affiliate_id).await?, "edge": crate::edge::edge_info(&state).await })))
}

#[handler]
async fn check_mine(depot: &mut Depot) -> Res {
    let state = app(depot).clone();
    let me = auth::affiliate(depot)?.clone();
    if !state.allow(&format!("check:{}", me.affiliate_id), 4, std::time::Duration::from_secs(300)) {
        return Err(ApiError::TooMany("you can check four times in five minutes".into()));
    }
    let checked = health::check_site(&state, me.affiliate_id).await?;
    audit::log(&state.db, &auth::principal(depot)?.actor(), "check_my_websites", "storefront", &me.affiliate_id.to_string(), json!({ "checked": checked })).await;
    Ok(Reply::ok(json!({ "checked": checked })))
}
