//! Publishing: each storefront is one static JSON file in the public bucket,
//! plus a shared loader, page script and style, and a list of hosts. A page on
//! an affiliate's own hosting only carries a tiny stub; everything it shows
//! comes from these files, so a change here reaches every site at once, and a
//! site keeps working if this server is down (ordering falls back to WhatsApp).

use serde::Serialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use sqlx::PgPool;
use uuid::Uuid;

use crate::{
    error::ApiError,
    modules::settings,
    rules::{self, STATES},
    state::AppState,
};

const LOADER: &str = include_str!("../../../assets/loader.js");
const STORE_JS: &str = include_str!("../../../assets/store.js");
const STORE_CSS: &str = include_str!("../../../assets/store.css");
const FORM_JS: &str = include_str!("../../../assets/form.js");
const PHP_LOADER: &str = include_str!("../../../assets/prep50-store.php");

pub fn loader_js() -> &'static str {
    LOADER
}
pub fn store_js() -> &'static str {
    STORE_JS
}
pub fn store_css() -> &'static str {
    STORE_CSS
}
pub fn form_js() -> &'static str {
    FORM_JS
}

/// Where published files go in the bucket. `v1` is the loader's contract: a
/// stub on an affiliate's host points at it, so it keeps working when the
/// files behind it are updated.
pub const ROOT: &str = "deacons/affiliates/";
pub const ASSETS: &str = "deacons/affiliates/v1/";
pub const SITES: &str = "deacons/affiliates/sites/";
pub const THEMES: &str = "deacons/affiliates/themes/";

#[derive(Serialize, Clone)]
pub struct Theme {
    pub id: i32,
    pub key: String,
    pub name: String,
    pub description: String,
    pub tokens: Value,
    pub html: String,
    pub css: String,
    pub font_url: String,
    pub is_default: bool,
    /// Shown in place of the store once an order has gone through (empty: a short message in the form).
    pub thanks_html: String,
    pub thanks_css: String,
}

#[derive(Serialize)]
pub struct Contact {
    pub phone: String,
    pub whatsapp: String,
    pub group_link: String,
    pub message: String,
}

#[derive(Serialize)]
pub struct SiteProduct {
    pub code: String,
    pub name: String,
    pub exam: String,
    pub books: i32,
    pub price: i64,
    pub price_text: String,
}

#[derive(Serialize)]
pub struct Snapshot {
    pub v: u8,
    pub slug: String,
    pub name: String,
    pub status: String,
    pub contact: Contact,
    /// Everything a theme can print: `{{phone}}`, `{{whatsapp_link}}`, `{{price_jamb}}`…
    pub vars: std::collections::BTreeMap<String, String>,
    pub theme: Theme,
    pub pixel_id: String,
    pub products: Vec<SiteProduct>,
    pub states: Vec<&'static str>,
    pub order_url: String,
    pub hit_url: String,
    pub assets: String,
    pub updated_at: String,
}

/// A short hash of the loader, script and style, so a page that has the old
/// ones cached fetches the new ones.
pub fn assets_version() -> String {
    let mut h = Sha256::new();
    for s in [LOADER, STORE_JS, STORE_CSS] {
        h.update(s.as_bytes());
    }
    hex::encode(h.finalize())[..10].to_string()
}

pub async fn theme_by_id(db: &PgPool, id: Option<i32>) -> Result<Theme, ApiError> {
    type Row = (i32, String, String, String, Value, String, String, String, bool, String, String);
    let q = "SELECT id, key, name, description, tokens, html, css, font_url, is_default, thanks_html, thanks_css FROM affiliates.theme";
    let row: Option<Row> = match id {
        Some(id) => sqlx::query_as(&format!("{q} WHERE id = $1")).bind(id).fetch_optional(db).await?,
        None => None,
    };
    let row = match row {
        Some(r) => Some(r),
        None => sqlx::query_as(&format!("{q} WHERE is_default")).fetch_optional(db).await?,
    };
    let (id, key, name, description, tokens, html, css, font_url, is_default, thanks_html, thanks_css) = row.ok_or_else(|| ApiError::Internal("there is no default theme".into()))?;
    Ok(Theme { id, key, name, description, tokens, html, css, font_url, is_default, thanks_html, thanks_css })
}

pub struct PriceRow {
    pub product_id: i32,
    pub code: String,
    pub name: String,
    pub exam: String,
    pub books: i32,
    pub default: i64,
    pub markup: i64,
    pub price: i64,
}

/// The active products with the affiliate's markup on each (capped by the setting).
pub async fn prices(db: &PgPool, affiliate: Uuid) -> Result<Vec<PriceRow>, ApiError> {
    let max = settings::get_i64(db, "max_markup", 0).await;
    let rows: Vec<(i32, String, String, String, i32, i32, Option<i32>)> = sqlx::query_as(
        "SELECT p.id, p.code, p.name, p.exam, p.books, p.price, x.markup FROM affiliates.product p
         LEFT JOIN affiliates.price x ON x.product_id = p.id AND x.affiliate_id = $1 WHERE p.active ORDER BY p.sort, p.id",
    )
    .bind(affiliate)
    .fetch_all(db)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(product_id, code, name, exam, books, default, markup)| {
            let sale = rules::quote(default as i64, markup.unwrap_or(0) as i64, max);
            PriceRow { product_id, code, name, exam, books, default: sale.base, markup: sale.markup, price: sale.amount }
        })
        .collect())
}

pub struct SiteRow {
    pub affiliate_id: Uuid,
    pub slug: String,
    /// The affiliate's own name.
    pub name: String,
    pub status: String,
    /// The affiliate's phone.
    pub phone: String,
    pub whatsapp_phone: String,
    pub theme_id: Option<i32>,
    pub pixel_id: String,
    pub display_name: String,
    pub site_phone: String,
    pub whatsapp_message: String,
    pub email: String,
    pub address: String,
    pub tagline: String,
    pub about: String,
    pub links: Value,
}

impl SiteRow {
    /// What the store calls itself.
    pub fn shown_name(&self) -> &str {
        if self.display_name.is_empty() {
            &self.name
        } else {
            &self.display_name
        }
    }

    /// The phone the store shows.
    pub fn shown_phone(&self) -> &str {
        if self.site_phone.is_empty() {
            &self.phone
        } else {
            &self.site_phone
        }
    }
}

pub async fn site_by_id(db: &PgPool, id: Uuid) -> Result<SiteRow, ApiError> {
    site_row(db, Some(id), None).await
}

pub async fn site_by_slug(db: &PgPool, slug: &str) -> Result<SiteRow, ApiError> {
    site_row(db, None, Some(slug)).await
}

async fn site_row(db: &PgPool, id: Option<Uuid>, slug: Option<&str>) -> Result<SiteRow, ApiError> {
    type Row = (Uuid, String, String, String, String, String, Option<i32>, String, String, String, String, String, String, String, String, Value);
    let r: Option<Row> = sqlx::query_as(
        "SELECT s.affiliate_id, s.slug, a.fullname, s.status, a.phone, s.whatsapp_phone, s.theme_id, s.pixel_id, s.display_name, s.phone, s.whatsapp_message, s.email, s.address, s.tagline, s.about, s.links
         FROM affiliates.site s JOIN public.affiliates a ON a.id = s.affiliate_id
         WHERE ($1::uuid IS NOT NULL AND s.affiliate_id = $1) OR ($2::text IS NOT NULL AND s.slug = $2)",
    )
    .bind(id)
    .bind(slug)
    .fetch_optional(db)
    .await?;
    let (affiliate_id, slug, name, status, phone, whatsapp_phone, theme_id, pixel_id, display_name, site_phone, whatsapp_message, email, address, tagline, about, links) = r.ok_or_else(|| ApiError::not_found("that storefront doesn't exist"))?;
    Ok(SiteRow { affiliate_id, slug, name, status, phone, whatsapp_phone, theme_id, pixel_id, display_name, site_phone, whatsapp_message, email, address, tagline, about, links })
}

/// The address storefronts send orders to: the `api_url` setting, else `PUBLIC_API_URL`,
/// else the address this request was reached on (which differs by caller, so set one).
pub async fn api_address(state: &AppState, req: &salvo::Request) -> String {
    let set = settings::get_string(&state.db, "api_url").await;
    if !set.is_empty() {
        return set.trim_end_matches('/').to_string();
    }
    if !state.cfg.public_url.is_empty() {
        return state.cfg.public_url.clone();
    }
    let h = req.headers();
    let host = h.get("x-forwarded-host").or_else(|| h.get("host")).and_then(|v| v.to_str().ok()).unwrap_or("localhost");
    let proto = h.get("x-forwarded-proto").and_then(|v| v.to_str().ok()).unwrap_or(if host.starts_with("localhost") || host.starts_with("127.") { "http" } else { "https" });
    format!("{proto}://{host}")
}

fn naira(n: i64) -> String {
    let digits = n.abs().to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    format!("₦{out}")
}

fn percent_encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// Everything a theme can print about a store, as plain text.
pub fn site_vars(site: &SiteRow, group_link: &str, message: &str, office_phone: &str, products: &[SiteProduct], assets_url: &str) -> std::collections::BTreeMap<String, String> {
    let mut v = std::collections::BTreeMap::new();
    let phone = site.shown_phone().to_string();
    let wa_source = if site.whatsapp_phone.is_empty() { phone.clone() } else { site.whatsapp_phone.clone() };
    let wa = rules::whatsapp_number(&wa_source);
    let text = if site.whatsapp_message.is_empty() { message } else { &site.whatsapp_message };
    let text = if text.is_empty() { "Hello, I would like to order Prep50 books." } else { text };
    v.insert("name".into(), site.shown_name().to_string());
    v.insert("tagline".into(), site.tagline.clone());
    v.insert("about".into(), site.about.clone());
    v.insert("call_link".into(), if phone.is_empty() { String::new() } else { format!("tel:{phone}") });
    v.insert("phone".into(), phone);
    v.insert("whatsapp_link".into(), if wa.is_empty() { String::new() } else { format!("https://wa.me/{wa}?text={}", percent_encode(text)) });
    v.insert("whatsapp_number".into(), wa);
    v.insert("whatsapp_group_link".into(), group_link.to_string());
    v.insert("office_call_link".into(), if office_phone.is_empty() { String::new() } else { format!("tel:{office_phone}") });
    v.insert("office_phone".into(), office_phone.to_string());
    v.insert("email_link".into(), if site.email.is_empty() { String::new() } else { format!("mailto:{}", site.email) });
    v.insert("email".into(), site.email.clone());
    v.insert("address".into(), site.address.clone());
    for k in super::profile::LINK_KEYS {
        v.insert(k.to_string(), site.links.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string());
    }
    v.insert("year".into(), chrono::Utc::now().format("%Y").to_string());
    v.insert("assets_url".into(), assets_url.to_string());
    v.insert("bundle_count".into(), products.len().to_string());
    v.insert("cheapest_price_text".into(), products.iter().map(|p| p.price).min().map(naira).unwrap_or_default());
    for p in products {
        let key = p.code.replace('-', "_");
        v.insert(format!("price_{key}"), p.price_text.clone());
        v.insert(format!("name_{key}"), p.name.clone());
    }
    let price = |c: &str| products.iter().find(|p| p.code == c).map(|p| p.price);
    if let (Some(j), Some(w), Some(b)) = (price("jamb"), price("waec"), price("both")) {
        v.insert("price_both_separately".into(), naira(j + w));
        v.insert("price_both_saving".into(), naira((j + w - b).max(0)));
    } else {
        v.insert("price_both_separately".into(), String::new());
        v.insert("price_both_saving".into(), String::new());
    }
    v
}

/// The address of the built-in pictures: the bucket when files are published there, else the server.
pub fn assets_url(state: &AppState, api_url: &str) -> String {
    if state.storage.configured() {
        state.storage.public_url(ASSETS)
    } else {
        format!("{api_url}/public/assets/")
    }
}

/// Where a theme's own files are loaded from (the bucket, or this server when there is none).
pub fn theme_url(state: &AppState, api_url: &str, theme_id: i32) -> String {
    if state.storage.configured() {
        state.storage.public_url(&format!("{THEMES}{theme_id}/"))
    } else {
        format!("{api_url}/public/assets/themes/{theme_id}/")
    }
}

pub async fn build_snapshot(state: &AppState, site: &SiteRow, api_url: &str) -> Result<Snapshot, ApiError> {
    let db = &state.db;
    let theme = theme_by_id(db, site.theme_id).await?;
    let products: Vec<SiteProduct> = prices(db, site.affiliate_id).await?.into_iter().map(|p| SiteProduct { price_text: naira(p.price), code: p.code, name: p.name, exam: p.exam, books: p.books, price: p.price }).collect();
    let wa = if site.whatsapp_phone.is_empty() { site.shown_phone() } else { &site.whatsapp_phone };
    let group_link = settings::get_string(db, "whatsapp_group_link").await;
    let message = settings::get_string(db, "whatsapp_message").await;
    let office_phone = settings::get_string(db, "office_phone").await;
    let mut vars = site_vars(site, &group_link, &message, &office_phone, &products, &assets_url(state, api_url));
    vars.insert("theme_url".into(), theme_url(state, api_url, theme.id));
    Ok(Snapshot {
        v: 2,
        slug: site.slug.clone(),
        name: site.shown_name().to_string(),
        status: site.status.clone(),
        contact: Contact { phone: site.shown_phone().to_string(), whatsapp: rules::whatsapp_number(wa), group_link, message },
        vars,
        theme,
        pixel_id: site.pixel_id.clone(),
        products,
        states: STATES.to_vec(),
        order_url: format!("{api_url}/public/orders"),
        hit_url: format!("{api_url}/public/hit"),
        assets: assets_version(),
        updated_at: String::new(),
    })
}

/// Identifies a snapshot's content (not when it was built).
fn hash_of(s: &Snapshot) -> String {
    hex::encode(Sha256::digest(serde_json::to_vec(s).unwrap_or_default()))
}

#[derive(Serialize)]
pub struct Published {
    pub slug: String,
    pub url: String,
    pub changed: bool,
    pub published_at: Option<chrono::DateTime<chrono::Utc>>,
}

fn not_configured() -> ApiError {
    ApiError::Internal("file storage isn't configured on the server, so storefronts can't be published".into())
}

fn upload_failed(what: &str, e: impl std::fmt::Display) -> ApiError {
    tracing::error!(error = %e, what, "publish failed");
    ApiError::Internal(format!("couldn't publish {what}: {e}"))
}

pub async fn publish_site(state: &AppState, id: Uuid, api_url: &str, force: bool) -> Result<Published, ApiError> {
    if !state.storage.configured() {
        return Err(not_configured());
    }
    let site = site_by_id(&state.db, id).await?;
    let mut snap = build_snapshot(state, &site, api_url).await?;
    let sum = hash_of(&snap);
    let current: Option<(String, chrono::DateTime<chrono::Utc>)> = sqlx::query_as("SELECT hash, published_at FROM affiliates.snapshot WHERE affiliate_id = $1").bind(id).fetch_optional(&state.db).await?;
    let key = format!("{SITES}{}.json", site.slug);
    let url = state.storage.public_url(&key);
    if let Some((h, at)) = &current {
        if *h == sum && !force {
            return Ok(Published { slug: site.slug, url, changed: false, published_at: Some(*at) });
        }
    }
    snap.updated_at = chrono::Utc::now().to_rfc3339();
    let body = serde_json::to_vec(&snap).map_err(ApiError::internal)?;
    state.storage.put_public(&key, "application/json", "public, max-age=60", body).await.map_err(|e| upload_failed("the storefront", e))?;
    // A host that keeps its own copy (the cPanel loader) looks at this small file to know when to fetch again.
    state.storage.put_public(&format!("{SITES}{}.hash", site.slug), "text/plain; charset=utf-8", "public, max-age=30", sum.clone().into_bytes()).await.map_err(|e| upload_failed("the storefront's hash", e))?;
    sqlx::query("INSERT INTO affiliates.snapshot (affiliate_id, hash, published_at) VALUES ($1, $2, now()) ON CONFLICT (affiliate_id) DO UPDATE SET hash = EXCLUDED.hash, published_at = now()")
        .bind(id)
        .bind(&sum)
        .execute(&state.db)
        .await?;
    publish_hosts(state).await?;
    Ok(Published { slug: site.slug, url, changed: true, published_at: Some(chrono::Utc::now()) })
}

/// The host -> storefront list a stub without `data-site` uses.
pub async fn publish_hosts(state: &AppState) -> Result<(), ApiError> {
    if !state.storage.configured() {
        return Err(not_configured());
    }
    let rows: Vec<(String, String)> = sqlx::query_as("SELECT d.host, s.slug FROM affiliates.domain d JOIN affiliates.site s ON s.affiliate_id = d.affiliate_id ORDER BY d.host").fetch_all(&state.db).await?;
    let map: serde_json::Map<String, Value> = rows.into_iter().map(|(h, s)| (h, json!(s))).collect();
    let body = serde_json::to_vec(&map).map_err(ApiError::internal)?;
    state.storage.put_public(&format!("{ROOT}hosts.json"), "application/json", "public, max-age=60", body).await.map_err(|e| upload_failed("the host list", e))
}

/// The loader, page script and style.
pub async fn publish_assets(state: &AppState) -> Result<(), ApiError> {
    if !state.storage.configured() {
        return Err(not_configured());
    }
    for (name, ct, body) in [("loader.js", "application/javascript; charset=utf-8", LOADER), ("store.js", "application/javascript; charset=utf-8", STORE_JS), ("store.css", "text/css; charset=utf-8", STORE_CSS), ("form.js", "application/javascript; charset=utf-8", FORM_JS)] {
        state.storage.put_public(&format!("{ASSETS}{name}"), ct, "public, max-age=300", body.as_bytes().to_vec()).await.map_err(|e| upload_failed(name, e))?;
    }
    // The pictures are bigger and rarely change: send them when the set has changed.
    let mut h = Sha256::new();
    for (name, bytes) in super::images::IMAGES.iter().chain(super::images::DOCS) {
        h.update(name.as_bytes());
        h.update(bytes.len().to_le_bytes());
    }
    let theme_files: Vec<(i32, String, String)> = sqlx::query_as("SELECT theme_id, path, content_type FROM affiliates.theme_asset ORDER BY theme_id, path").fetch_all(&state.db).await?;
    for (id, path, _) in &theme_files {
        h.update(id.to_le_bytes());
        h.update(path.as_bytes());
    }
    let sizes: Vec<i32> = sqlx::query_scalar("SELECT size FROM affiliates.theme_asset ORDER BY theme_id, path").fetch_all(&state.db).await?;
    for n in sizes {
        h.update(n.to_le_bytes());
    }
    let version = hex::encode(h.finalize());
    if settings::get_string(&state.db, "published_images").await != version {
        for (id, path, ct) in &theme_files {
            let bytes: Vec<u8> = sqlx::query_scalar("SELECT bytes FROM affiliates.theme_asset WHERE theme_id = $1 AND path = $2").bind(id).bind(path).fetch_one(&state.db).await?;
            state.storage.put_public(&format!("{THEMES}{id}/{path}"), ct, "public, max-age=3600", bytes).await.map_err(|e| upload_failed(path, e))?;
        }
        for (name, bytes) in super::images::IMAGES {
            state.storage.put_public(&format!("{ASSETS}img/{name}"), "image/jpeg", "public, max-age=86400", bytes.to_vec()).await.map_err(|e| upload_failed(name, e))?;
        }
        for (name, bytes) in super::images::DOCS {
            state.storage.put_public(&format!("{ASSETS}docs/{name}"), "application/pdf", "public, max-age=86400", bytes.to_vec()).await.map_err(|e| upload_failed(name, e))?;
        }
        sqlx::query("INSERT INTO server.setting (key, value) VALUES ('published_images', to_jsonb($1::text)) ON CONFLICT (key) DO UPDATE SET value = EXCLUDED.value, updated_at = now()").bind(&version).execute(&state.db).await?;
    }
    Ok(())
}

/// The assets, the host list and every storefront.
pub async fn publish_all(state: &AppState, api_url: &str, force: bool) -> Result<Vec<Published>, ApiError> {
    publish_assets(state).await?;
    let ids: Vec<Uuid> = sqlx::query_scalar("SELECT affiliate_id FROM affiliates.site ORDER BY created_at").fetch_all(&state.db).await?;
    let mut out = Vec::with_capacity(ids.len());
    for id in ids {
        out.push(publish_site(state, id, api_url, force).await?);
    }
    publish_hosts(state).await?;
    Ok(out)
}

/// What shows in the page until the store has loaded (and stays if the bucket can't be reached at all), so it carries a way to order.
fn fallback_text(phone: &str) -> String {
    match crate::util::normalize_phone(phone) {
        Some(p) => format!("Prep50 Books: call or WhatsApp <a href=\"tel:{p}\">{p}</a> to order."),
        None => "Prep50 Books: please try again in a moment.".to_string(),
    }
}

/// What a site's host needs: one block of HTML.
pub fn embed_snippet(state: &AppState, slug: &str, phone: &str) -> String {
    let fallback = fallback_text(phone);
    format!(
        "<div id=\"prep50-store\"><p style=\"font:16px system-ui,sans-serif;text-align:center;padding:48px 16px\">{fallback}</p></div>\n<script src=\"{}\" data-site=\"{slug}\" async></script>",
        state.storage.public_url(&format!("{ASSETS}loader.js"))
    )
}

/// The picture a shared link shows (WhatsApp, Facebook, X): books on a table, from the published pictures.
const SHARE_IMAGE: &str = "both_ssce_and_utme.jpg";

pub fn site_description(name: &str, tagline: &str) -> String {
    if tagline.trim().is_empty() { format!("{name}: Prep50 past questions for WAEC, NECO and JAMB.") } else { tagline.trim().to_string() }
}

/// The favicon and the tags that make a shared link look right: title, description, picture. `url` is the
/// page's own address when it is known. These must be in the HTML itself, since a chat app reads the page without running scripts.
pub fn share_head(state: &AppState, name: &str, tagline: &str, title: &str, url: Option<&str>) -> String {
    let icon = html_escape(&state.storage.public_url(&format!("{ASSETS}img/favicon.png")));
    let image = html_escape(&state.storage.public_url(&format!("{ASSETS}img/{SHARE_IMAGE}")));
    let (name, title, desc) = (html_escape(name), html_escape(title), html_escape(&site_description(name, tagline)));
    let url = url.map(|u| format!("<meta property=\"og:url\" content=\"{}\">", html_escape(u))).unwrap_or_default();
    format!(
        "<title>{title}</title><meta name=\"description\" content=\"{desc}\"><link rel=\"icon\" type=\"image/png\" href=\"{icon}\"><link rel=\"apple-touch-icon\" href=\"{icon}\">\
<meta property=\"og:type\" content=\"website\"><meta property=\"og:site_name\" content=\"{name}\"><meta property=\"og:title\" content=\"{title}\"><meta property=\"og:description\" content=\"{desc}\">{url}\
<meta property=\"og:image\" content=\"{image}\"><meta property=\"og:image:width\" content=\"900\"><meta property=\"og:image:height\" content=\"545\"><meta property=\"og:image:alt\" content=\"Prep50 past questions books for WAEC, NECO and JAMB\"><meta property=\"og:locale\" content=\"en_NG\">\
<meta name=\"twitter:card\" content=\"summary_large_image\"><meta name=\"twitter:title\" content=\"{title}\"><meta name=\"twitter:description\" content=\"{desc}\"><meta name=\"twitter:image\" content=\"{image}\">"
    )
}

pub fn favicon_url(state: &AppState) -> String {
    state.storage.public_url(&format!("{ASSETS}img/favicon.png"))
}

/// One file the affiliate's host needs: where it goes and what is in it.
#[derive(Serialize)]
pub struct GuideFile {
    pub path: &'static str,
    pub code: String,
}

/// The two ways to put a store on the affiliate's own hosting, as complete files.
///   static: an `index.html` and a `thank-you/index.html` that each hold the snippet.
///   php:    an `index.php` that keeps its own copy of the store, and a `thank-you/index.php` that points at it.
#[derive(Serialize)]
pub struct Guide {
    #[serde(rename = "static")]
    pub static_files: Vec<GuideFile>,
    pub php: Vec<GuideFile>,
    /// For a page that keeps its own design: only the order form is connected.
    pub custom: Vec<GuideFile>,
}

fn html_escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

pub fn guide(state: &AppState, slug: &str, name: &str, tagline: &str, phone: &str, api: &str) -> Guide {
    let snippet = embed_snippet(state, slug, phone);
    let title = if name.trim().is_empty() { "Prep50 Books" } else { name.trim() };
    let title_name = title;
    let page = |title: &str| {
        format!(
            "<!doctype html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n<meta name=\"viewport\" content=\"width=device-width,initial-scale=1\">\n{}\n<style>html,body{{margin:0}}</style>\n</head>\n<body>\n{snippet}\n</body>\n</html>\n",
            share_head(state, title_name, tagline, title, None).replace("><", ">\n<")
        )
    };
    let root = state.storage.public_url(SITES).trim_end_matches("sites/").to_string();
    let php_text = |s: &str| s.replace('\\', "").replace('\'', "\u{2019}").replace("*/", "").replace('\n', " ");
    let php = PHP_LOADER
        .replace("{{SLUG}}", &php_text(slug))
        .replace("{{ROOT}}", &php_text(&root))
        .replace("{{NAME}}", &php_text(title))
        .replace("{{ICON}}", &php_text(&favicon_url(state)))
        .replace("{{IMAGE}}", &php_text(&state.storage.public_url(&format!("{ASSETS}img/{SHARE_IMAGE}"))))
        .replace("{{FALLBACK}}", &fallback_text(phone));
    let form_url = state.storage.public_url(&format!("{ASSETS}form.js"));
    let form_html = format!(
        "<form data-p50-form data-site=\"{slug}\" data-success=\"/thank-you\">\n  <label>Full name <input name=\"full_name\" autocomplete=\"name\"></label>\n  <label>Phone number <input name=\"phone\" type=\"tel\" autocomplete=\"tel\"></label>\n  <label>Email address <input name=\"email\" type=\"email\" autocomplete=\"email\"></label>\n  <label>State\n    <select name=\"state\" data-p50-states>\n      <option value=\"\">Select state</option>\n    </select>\n  </label>\n  <label>Delivery address <textarea name=\"address\" rows=\"3\"></textarea></label>\n\n  <fieldset>\n    <legend>What are you ordering?</legend>\n    <!-- The bundles and today's prices are drawn here from the store: change them in the dashboard, not on the page. -->\n    <div data-p50-bundles></div>\n    <p>Total: <b data-p50-total></b></p>\n  </fieldset>\n\n  <p data-p50-error></p>\n  <button type=\"submit\">Place my order</button>\n</form>\n\n<script src=\"{form_url}\" async></script>\n"
    );
    let framework_js = format!(
        "// For a page built with React, Vue or similar: read the bundles and send the order yourself.\n// The bundles and today's prices belong to the store: GET {api}/public/site/{slug} answers {{ data: {{ products: [{{ code, name, price, books }}], states: [...] }} }}.\n// Everything in `bundles` makes one order with one number (add `separate: true` for one order per bundle).\nconst res = await fetch(\"{api}/public/orders\", {{\n  method: \"POST\",\n  headers: {{ \"Content-Type\": \"application/json\" }},\n  body: JSON.stringify({{\n    site: \"{slug}\",\n    full_name, phone, email, state, address,\n    bundles: [\"jamb-science\", \"waec-art\"],   // code, or code-stream (science, art, commercial)\n  }}),\n}});\nconst body = await res.json();\nif (!res.ok) throw new Error(body.error?.message ?? \"We couldn't send your order\");\nconst {{ ref, amount, item }} = body.data;   // the order number, the total and what was ordered, priced by the server\n"
    );
    Guide {
        custom: vec![GuideFile { path: "order-form.html", code: form_html }, GuideFile { path: "order.js", code: framework_js }],
        static_files: vec![GuideFile { path: "index.html", code: page(title) }, GuideFile { path: "thank-you/index.html", code: page(&format!("Thank you | {title}")) }],
        php: vec![GuideFile { path: "index.php", code: php }, GuideFile { path: "thank-you/index.php", code: "<?php\n// The thank-you page is the same store: it shows the thank-you view when opened at /thank-you.\nrequire __DIR__ . '/../index.php';\n".to_string() }],
    }
}

/// Whether what is published still matches what the database now says.
pub async fn pending(state: &AppState, id: Uuid, api_url: &str) -> Result<bool, ApiError> {
    let site = site_by_id(&state.db, id).await?;
    let snap = build_snapshot(state, &site, api_url).await?;
    let current: Option<String> = sqlx::query_scalar("SELECT hash FROM affiliates.snapshot WHERE affiliate_id = $1").bind(id).fetch_optional(&state.db).await?;
    Ok(current.as_deref() != Some(hash_of(&snap).as_str()))
}

/// Saves an affiliate's markups (product id -> naira). 0 goes back to the default price.
pub async fn set_markups(db: &PgPool, affiliate: Uuid, markups: &std::collections::BTreeMap<i32, i64>) -> Result<(), ApiError> {
    let max = settings::get_i64(db, "max_markup", 0).await;
    let known: Vec<i32> = sqlx::query_scalar("SELECT id FROM affiliates.product WHERE active").fetch_all(db).await?;
    let mut tx = db.begin().await?;
    for (pid, m) in markups {
        if !known.contains(pid) {
            return Err(ApiError::bad("that product isn't on sale"));
        }
        if *m < 0 {
            return Err(ApiError::bad("a markup can't be negative"));
        }
        if max > 0 && *m > max {
            return Err(ApiError::bad(format!("a markup can be at most ₦{max}")));
        }
        if *m == 0 {
            sqlx::query("DELETE FROM affiliates.price WHERE affiliate_id = $1 AND product_id = $2").bind(affiliate).bind(pid).execute(&mut *tx).await?;
        } else {
            sqlx::query("INSERT INTO affiliates.price (affiliate_id, product_id, markup) VALUES ($1,$2,$3) ON CONFLICT (affiliate_id, product_id) DO UPDATE SET markup = EXCLUDED.markup, updated_at = now()")
                .bind(affiliate)
                .bind(pid)
                .bind(*m as i32)
                .execute(&mut *tx)
                .await?;
        }
    }
    tx.commit().await?;
    Ok(())
}
