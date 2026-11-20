//! Managing storefronts: what is on sale and at what default price, themes,
//! each affiliate's page (slug, domains, markups, look), and publishing.

use std::collections::BTreeMap;

use regex::Regex;
use salvo::prelude::*;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sqlx::FromRow;
use std::sync::LazyLock;
use uuid::Uuid;

use crate::{
    audit, auth,
    error::{ApiError, Reply, Res},
    modules::health,
    rules,
    state::app,
};

pub mod images;
pub mod profile;
pub mod publish;
pub mod themes;

pub fn router() -> Router {
    Router::new()
        .push(Router::with_path("products").get(products).post(save_product))
        .push(Router::with_path("products/{id}").put(save_product))
        .push(Router::with_path("themes").get(list_themes).post(save_theme))
        .push(Router::with_path("themes/{id}").put(save_theme).delete(delete_theme))
        .push(Router::with_path("themes/{id}/duplicate").post(duplicate_theme))
        .push(Router::with_path("themes/{id}/assets").get(theme_assets).put(put_theme_asset).delete(delete_theme_asset))
        .push(Router::with_path("theme-reference").get(theme_reference))
        .push(Router::with_path("sites/{id}/preview").get(preview_site))
        .push(Router::with_path("themes/{id}/default").post(default_theme))
        .push(Router::with_path("sites").get(list_sites).post(create_site))
        .push(Router::with_path("sites/{id}").get(show_site).put(update_site))
        .push(Router::with_path("sites/{id}/domains").post(add_domain))
        .push(Router::with_path("sites/{id}/domains/status").get(domain_status))
        .push(Router::with_path("sites/{id}/domains/{host}").put(set_domain_mode).delete(remove_domain))
        .push(Router::with_path("sites/{id}/prices").put(set_prices))
        .push(Router::with_path("sites/{id}/publish").post(publish_one))
        .push(Router::with_path("sites/{id}/check").post(check_one))
        .push(Router::with_path("sites/{id}/performance").get(site_performance))
        .push(Router::with_path("performance").get(performance))
        .push(Router::with_path("check").post(check_everything))
        .push(Router::with_path("publish").post(publish_everything))
}

static CODE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[a-z][a-z0-9_-]{1,39}$").unwrap());
static SLUG: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[a-z][a-z0-9-]{1,39}$").unwrap());
static COLOUR: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^#[0-9a-fA-F]{6}$").unwrap());
static RADIUS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\d{1,2}px$").unwrap());

fn site_id(req: &Request) -> Result<Uuid, ApiError> {
    req.param::<String>("id").and_then(|s| Uuid::parse_str(&s).ok()).ok_or_else(|| ApiError::bad("that isn't a valid id"))
}

// ── Products ────────────────────────────────────────────────────────────────

#[derive(Serialize, FromRow)]
struct Product {
    id: i32,
    code: String,
    name: String,
    item: String,
    exam: String,
    books: i32,
    books_config: Value,
    price: i32,
    sort: i32,
    active: bool,
}

const PRODUCT_COLS: &str = "id, code, name, item, exam, books, books_config, price, sort, active";

#[handler]
async fn products(depot: &mut Depot) -> Res {
    let state = app(depot).clone();
    let rows: Vec<Product> = sqlx::query_as(&format!("SELECT {PRODUCT_COLS} FROM affiliates.product ORDER BY sort, id")).fetch_all(&state.db).await?;
    Ok(Reply::ok(rows))
}

#[derive(Deserialize)]
struct ProductBody {
    code: String,
    name: String,
    item: Option<String>,
    exam: Option<String>,
    books: i32,
    books_config: Option<Value>,
    price: i32,
    sort: Option<i32>,
    active: Option<bool>,
}

#[handler]
async fn save_product(req: &mut Request, depot: &mut Depot) -> Res {
    let state = app(depot).clone();
    let id = req.param::<i32>("id");
    let b: ProductBody = req.parse_json().await?;
    let code = b.code.trim().to_lowercase();
    let exam = b.exam.unwrap_or_default().trim().to_lowercase();
    if !CODE.is_match(&code) {
        return Err(ApiError::bad("the code is lowercase letters, digits, - or _, starting with a letter"));
    }
    if b.name.trim().is_empty() {
        return Err(ApiError::bad("give the product a name"));
    }
    if !matches!(exam.as_str(), "" | "jamb" | "waec" | "both") {
        return Err(ApiError::bad("exam is jamb, waec or both"));
    }
    if !(0..=10_000_000).contains(&b.price) {
        return Err(ApiError::bad("the price must be a whole number of naira"));
    }
    if !(0..=100).contains(&b.books) {
        return Err(ApiError::bad("books must be from 0 to 100"));
    }
    // A fixed list of subjects (so a delivery knows what leaves stock), if given.
    let config = match &b.books_config {
        Some(c) if c.as_object().map(|m| !m.is_empty()).unwrap_or(false) => json!(crate::modules::orders::clean_books(c)?),
        _ => json!({}),
    };
    let item = b.item.unwrap_or_default().trim().to_string();
    let item = if item.is_empty() { b.name.trim().to_string() } else { item };
    let row: Product = match id {
        Some(id) => sqlx::query_as(&format!("UPDATE affiliates.product SET code=$2, name=$3, item=$4, exam=$5, books=$6, books_config=$7, price=$8, sort=$9, active=$10, updated_at=now() WHERE id=$1 RETURNING {PRODUCT_COLS}"))
            .bind(id)
            .bind(&code)
            .bind(b.name.trim())
            .bind(&item)
            .bind(&exam)
            .bind(b.books)
            .bind(&config)
            .bind(b.price)
            .bind(b.sort.unwrap_or(0))
            .bind(b.active.unwrap_or(true))
            .fetch_one(&state.db)
            .await,
        None => sqlx::query_as(&format!("INSERT INTO affiliates.product (code, name, item, exam, books, books_config, price, sort, active) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9) RETURNING {PRODUCT_COLS}"))
            .bind(&code)
            .bind(b.name.trim())
            .bind(&item)
            .bind(&exam)
            .bind(b.books)
            .bind(&config)
            .bind(b.price)
            .bind(b.sort.unwrap_or(0))
            .bind(b.active.unwrap_or(true))
            .fetch_one(&state.db)
            .await,
    }
    .map_err(|e| match ApiError::from(e) {
        ApiError::Conflict(_) => ApiError::conflict("another product already uses that code"),
        o => o,
    })?;
    audit::log(&state.db, &auth::principal(depot)?.actor(), if id.is_some() { "update_product" } else { "create_product" }, "product", &row.id.to_string(), json!({ "code": row.code, "price": row.price })).await;
    Ok(Reply::ok(row))
}

// ── Themes ──────────────────────────────────────────────────────────────────

#[derive(Serialize, FromRow)]
pub struct ThemeRow {
    id: i32,
    key: String,
    name: String,
    description: String,
    tokens: Value,
    html: String,
    css: String,
    font_url: String,
    thanks_html: String,
    thanks_css: String,
    builtin: bool,
    is_default: bool,
    sites: i64,
}

const THEME_COLS: &str = "t.id, t.key, t.name, t.description, t.tokens, t.html, t.css, t.font_url, t.thanks_html, t.thanks_css, t.builtin, t.is_default, (SELECT count(*) FROM affiliates.site s WHERE s.theme_id = t.id OR (t.is_default AND s.theme_id IS NULL)) AS sites";
const TOKENS: [&str; 8] = ["primary", "primaryText", "accent", "background", "surface", "text", "muted", "radius"];

pub async fn all_themes(db: &sqlx::PgPool) -> Result<Vec<ThemeRow>, ApiError> {
    let rows: Vec<ThemeRow> = sqlx::query_as(&format!("SELECT {THEME_COLS} FROM affiliates.theme t ORDER BY t.is_default DESC, t.builtin DESC, t.id")).fetch_all(db).await?;
    Ok(rows)
}

#[handler]
async fn list_themes(depot: &mut Depot) -> Res {
    let state = app(depot).clone();
    Ok(Reply::ok(all_themes(&state.db).await?))
}

/// The placeholders a theme can use, for the editor.
#[handler]
async fn theme_reference() -> Res {
    Ok(Reply::ok(themes::reference()))
}

#[derive(Deserialize)]
struct ThemeBody {
    key: String,
    name: String,
    description: Option<String>,
    tokens: BTreeMap<String, String>,
    html: String,
    css: Option<String>,
    font_url: Option<String>,
    thanks_html: Option<String>,
    thanks_css: Option<String>,
}

#[handler]
async fn save_theme(req: &mut Request, depot: &mut Depot) -> Res {
    let state = app(depot).clone();
    let id = req.param::<i32>("id");
    let b: ThemeBody = req.parse_json().await?;
    let key = b.key.trim().to_lowercase();
    if !CODE.is_match(&key) {
        return Err(ApiError::bad("the key is lowercase letters, digits, - or _, starting with a letter"));
    }
    if b.name.trim().is_empty() {
        return Err(ApiError::bad("give the theme a name"));
    }
    let css = b.css.unwrap_or_default();
    let font = b.font_url.unwrap_or_default().trim().to_string();
    themes::validate(&b.html, &css, &font).map_err(ApiError::bad)?;
    let thanks_html = b.thanks_html.unwrap_or_default();
    let thanks_css = b.thanks_css.unwrap_or_default();
    themes::validate_thanks(&thanks_html, &thanks_css).map_err(|e| ApiError::bad(format!("thank-you page: {e}")))?;
    let mut tokens = serde_json::Map::new();
    for k in TOKENS {
        let v = b.tokens.get(k).map(|s| s.trim()).unwrap_or("");
        let ok = if k == "radius" { RADIUS.is_match(v) } else { COLOUR.is_match(v) };
        if !ok {
            return Err(ApiError::bad(if k == "radius" { "radius is a size like 16px".to_string() } else { format!("{k} is a colour like #2f3bff") }));
        }
        tokens.insert(k.to_string(), json!(v));
    }
    let new_id: i32 = match id {
        Some(id) => sqlx::query_scalar("UPDATE affiliates.theme SET key=$2, name=$3, description=$4, tokens=$5, html=$6, css=$7, font_url=$8, thanks_html=$9, thanks_css=$10, updated_at=now() WHERE id=$1 RETURNING id").bind(id).bind(&key).bind(b.name.trim()).bind(b.description.as_deref().unwrap_or("").trim()).bind(Value::Object(tokens)).bind(&b.html).bind(&css).bind(&font).bind(&thanks_html).bind(&thanks_css).fetch_one(&state.db).await,
        None => sqlx::query_scalar("INSERT INTO affiliates.theme (key, name, description, tokens, html, css, font_url, thanks_html, thanks_css) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9) RETURNING id").bind(&key).bind(b.name.trim()).bind(b.description.as_deref().unwrap_or("").trim()).bind(Value::Object(tokens)).bind(&b.html).bind(&css).bind(&font).bind(&thanks_html).bind(&thanks_css).fetch_one(&state.db).await,
    }
    .map_err(|e| match ApiError::from(e) {
        ApiError::Conflict(_) => ApiError::conflict("another theme already uses that key"),
        o => o,
    })?;
    audit::log(&state.db, &auth::principal(depot)?.actor(), if id.is_some() { "update_theme" } else { "create_theme" }, "theme", &new_id.to_string(), json!({ "key": key })).await;
    let row: ThemeRow = sqlx::query_as(&format!("SELECT {THEME_COLS} FROM affiliates.theme t WHERE t.id = $1")).bind(new_id).fetch_one(&state.db).await?;
    Ok(Reply::ok(row))
}

// ── A theme's own files ─────────────────────────────────────────────────────

const ASSET_TYPES: &[(&str, &str)] = &[
    ("png", "image/png"),
    ("jpg", "image/jpeg"),
    ("jpeg", "image/jpeg"),
    ("gif", "image/gif"),
    ("webp", "image/webp"),
    ("avif", "image/avif"),
    ("ico", "image/x-icon"),
    ("woff", "font/woff"),
    ("woff2", "font/woff2"),
    ("ttf", "font/ttf"),
    ("otf", "font/otf"),
    ("pdf", "application/pdf"),
];
const ASSET_MAX: usize = 2 * 1024 * 1024;
const ASSET_TOTAL: i64 = 12 * 1024 * 1024;
const ASSET_FILES: i64 = 60;
static ASSET_PATH: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[A-Za-z0-9][A-Za-z0-9._/-]{0,119}$").unwrap());

/// The content type for a file name, or why it isn't allowed. The type comes from the extension, never from the upload.
fn asset_type(path: &str) -> Result<&'static str, ApiError> {
    if !ASSET_PATH.is_match(path) || path.contains("..") || path.contains("//") || path.ends_with('/') {
        return Err(ApiError::bad("a file name uses letters, digits, . _ - and / only (for example img/hero.jpg)"));
    }
    let ext = path.rsplit('.').next().unwrap_or("").to_lowercase();
    ASSET_TYPES.iter().find(|(e, _)| *e == ext).map(|(_, t)| *t).ok_or_else(|| ApiError::bad("themes can hold png, jpg, gif, webp, avif, ico, woff, woff2, ttf, otf and pdf files"))
}

#[handler]
async fn theme_assets(req: &mut Request, depot: &mut Depot) -> Res {
    let state = app(depot).clone();
    let id = req.param::<i32>("id").ok_or_else(|| ApiError::bad("that isn't a valid id"))?;
    let rows: Vec<(String, i32, String)> = sqlx::query_as("SELECT path, size, content_type FROM affiliates.theme_asset WHERE theme_id = $1 ORDER BY path").bind(id).fetch_all(&state.db).await?;
    let api = publish::api_address(&state, req).await;
    let files: Vec<Value> = rows.into_iter().map(|(path, size, content_type)| json!({ "path": path, "size": size, "content_type": content_type })).collect();
    Ok(Reply::ok(json!({ "base_url": publish::theme_url(&state, &api, id), "files": files, "limits": { "file": ASSET_MAX, "total": ASSET_TOTAL, "count": ASSET_FILES } })))
}

#[handler]
async fn put_theme_asset(req: &mut Request, depot: &mut Depot) -> Res {
    let state = app(depot).clone();
    let id = req.param::<i32>("id").ok_or_else(|| ApiError::bad("that isn't a valid id"))?;
    let path = req.query::<String>("path").unwrap_or_default();
    let ct = asset_type(&path)?;
    let exists: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM affiliates.theme WHERE id = $1)").bind(id).fetch_one(&state.db).await?;
    if !exists {
        return Err(ApiError::not_found("that theme doesn't exist"));
    }
    let bytes = req.payload_with_max_size(ASSET_MAX + 1).await.map_err(|_| ApiError::bad("a file can be 2 MB at most"))?.to_vec();
    if bytes.is_empty() || bytes.len() > ASSET_MAX {
        return Err(ApiError::bad(if bytes.is_empty() { "the file is empty" } else { "a file can be 2 MB at most" }));
    }
    let (count, total): (i64, i64) = sqlx::query_as("SELECT count(*), coalesce(sum(size), 0)::bigint FROM affiliates.theme_asset WHERE theme_id = $1 AND path <> $2").bind(id).bind(&path).fetch_one(&state.db).await?;
    if count >= ASSET_FILES || total + bytes.len() as i64 > ASSET_TOTAL {
        return Err(ApiError::bad("a theme can hold 60 files and 12 MB in all"));
    }
    if state.storage.configured() {
        state.storage.put_public(&format!("{}{id}/{path}", publish::THEMES), ct, "public, max-age=3600", bytes.clone()).await.map_err(|e| ApiError::Internal(format!("couldn't store {path}: {e}")))?;
    }
    sqlx::query("INSERT INTO affiliates.theme_asset (theme_id, path, content_type, size, bytes) VALUES ($1,$2,$3,$4,$5) ON CONFLICT (theme_id, path) DO UPDATE SET content_type = EXCLUDED.content_type, size = EXCLUDED.size, bytes = EXCLUDED.bytes, created_at = now()")
        .bind(id)
        .bind(&path)
        .bind(ct)
        .bind(bytes.len() as i32)
        .bind(&bytes)
        .execute(&state.db)
        .await?;
    audit::log(&state.db, &auth::principal(depot)?.actor(), "upload_theme_file", "theme", &id.to_string(), json!({ "path": path, "size": bytes.len() })).await;
    Ok(Reply::ok(json!({ "path": path, "size": bytes.len(), "content_type": ct })))
}

#[handler]
async fn delete_theme_asset(req: &mut Request, depot: &mut Depot) -> Res {
    let state = app(depot).clone();
    let id = req.param::<i32>("id").ok_or_else(|| ApiError::bad("that isn't a valid id"))?;
    let path = req.query::<String>("path").unwrap_or_default();
    let n = sqlx::query("DELETE FROM affiliates.theme_asset WHERE theme_id = $1 AND path = $2").bind(id).bind(&path).execute(&state.db).await?.rows_affected();
    if n == 0 {
        return Err(ApiError::not_found("that file isn't in the theme"));
    }
    if let Err(e) = state.storage.delete(&format!("{}{id}/{path}", publish::THEMES)).await {
        tracing::warn!(error = %e, path, "couldn't remove a theme file from the bucket");
    }
    audit::log(&state.db, &auth::principal(depot)?.actor(), "delete_theme_file", "theme", &id.to_string(), json!({ "path": path })).await;
    Ok(Reply::done())
}

/// Copies a theme's files to another theme (a duplicate), in the database and the bucket.
async fn copy_theme_assets(state: &crate::state::AppState, from: i32, to: i32) -> Result<(), ApiError> {
    sqlx::query("INSERT INTO affiliates.theme_asset (theme_id, path, content_type, size, bytes) SELECT $2, path, content_type, size, bytes FROM affiliates.theme_asset WHERE theme_id = $1").bind(from).bind(to).execute(&state.db).await?;
    if state.storage.configured() {
        let rows: Vec<(String, String, Vec<u8>)> = sqlx::query_as("SELECT path, content_type, bytes FROM affiliates.theme_asset WHERE theme_id = $1").bind(to).fetch_all(&state.db).await?;
        for (path, ct, bytes) in rows {
            if let Err(e) = state.storage.put_public(&format!("{}{to}/{path}", publish::THEMES), &ct, "public, max-age=3600", bytes).await {
                tracing::warn!(error = %e, path, "couldn't copy a theme file to the bucket (publishing will retry)");
            }
        }
    }
    Ok(())
}

/// A copy to edit (the original stays as it is).
#[handler]
async fn duplicate_theme(req: &mut Request, depot: &mut Depot) -> Res {
    let state = app(depot).clone();
    let id = req.param::<i32>("id").ok_or_else(|| ApiError::bad("that isn't a valid id"))?;
    let (key, name): (String, String) = sqlx::query_as("SELECT key, name FROM affiliates.theme WHERE id = $1").bind(id).fetch_optional(&state.db).await?.ok_or_else(|| ApiError::not_found("that theme doesn't exist"))?;
    let mut n = 2;
    let new_key = loop {
        let k = format!("{key}-{n}");
        let taken: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM affiliates.theme WHERE key = $1)").bind(&k).fetch_one(&state.db).await?;
        if !taken {
            break k;
        }
        n += 1;
    };
    let new_id: i32 = sqlx::query_scalar("INSERT INTO affiliates.theme (key, name, description, tokens, html, css, font_url, thanks_html, thanks_css) SELECT $2, $3, description, tokens, html, css, font_url, thanks_html, thanks_css FROM affiliates.theme WHERE id = $1 RETURNING id")
        .bind(id)
        .bind(&new_key)
        .bind(format!("{name} (copy)"))
        .fetch_one(&state.db)
        .await?;
    copy_theme_assets(&state, id, new_id).await?;
    audit::log(&state.db, &auth::principal(depot)?.actor(), "duplicate_theme", "theme", &new_id.to_string(), json!({ "from": key })).await;
    let row: ThemeRow = sqlx::query_as(&format!("SELECT {THEME_COLS} FROM affiliates.theme t WHERE t.id = $1")).bind(new_id).fetch_one(&state.db).await?;
    Ok(Reply::ok(row))
}

/// Stores using a deleted theme fall back to the default.
#[handler]
async fn delete_theme(req: &mut Request, depot: &mut Depot) -> Res {
    let state = app(depot).clone();
    let id = req.param::<i32>("id").ok_or_else(|| ApiError::bad("that isn't a valid id"))?;
    let row: Option<(bool, bool)> = sqlx::query_as("SELECT is_default, builtin FROM affiliates.theme WHERE id = $1").bind(id).fetch_optional(&state.db).await?;
    match row {
        None => return Err(ApiError::not_found("that theme doesn't exist")),
        Some((true, _)) => return Err(ApiError::bad("this is the default theme; make another the default first")),
        _ => {}
    }
    let files: Vec<String> = sqlx::query_scalar("SELECT path FROM affiliates.theme_asset WHERE theme_id = $1").bind(id).fetch_all(&state.db).await?;
    sqlx::query("DELETE FROM affiliates.theme WHERE id = $1").bind(id).execute(&state.db).await?;
    for f in files {
        let _ = state.storage.delete(&format!("{}{id}/{f}", publish::THEMES)).await;
    }
    audit::log(&state.db, &auth::principal(depot)?.actor(), "delete_theme", "theme", &id.to_string(), json!({})).await;
    Ok(Reply::done())
}

#[handler]
async fn default_theme(req: &mut Request, depot: &mut Depot) -> Res {
    let state = app(depot).clone();
    let id = req.param::<i32>("id").ok_or_else(|| ApiError::bad("that isn't a valid id"))?;
    let mut tx = state.db.begin().await?;
    let exists: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM affiliates.theme WHERE id = $1)").bind(id).fetch_one(&mut *tx).await?;
    if !exists {
        return Err(ApiError::not_found("that theme doesn't exist"));
    }
    sqlx::query("UPDATE affiliates.theme SET is_default = false WHERE is_default").execute(&mut *tx).await?;
    sqlx::query("UPDATE affiliates.theme SET is_default = true WHERE id = $1").bind(id).execute(&mut *tx).await?;
    tx.commit().await?;
    audit::log(&state.db, &auth::principal(depot)?.actor(), "default_theme", "theme", &id.to_string(), json!({})).await;
    Ok(Reply::done())
}

// ── Storefronts ─────────────────────────────────────────────────────────────

#[derive(Serialize, FromRow)]
struct SiteSummary {
    affiliate_id: Uuid,
    slug: String,
    name: String,
    status: String,
    theme: Option<String>,
    domains: Vec<String>,
    orders: i64,
    published_at: Option<chrono::DateTime<chrono::Utc>>,
}

#[handler]
async fn list_sites(req: &mut Request, depot: &mut Depot) -> Res {
    let state = app(depot).clone();
    let rows: Vec<SiteSummary> = sqlx::query_as(
        "SELECT s.affiliate_id, s.slug, a.fullname AS name, s.status, t.name AS theme,
            coalesce((SELECT array_agg(d.host ORDER BY d.host) FROM affiliates.domain d WHERE d.affiliate_id = s.affiliate_id), '{}') AS domains,
            (SELECT count(*) FROM public.orders o WHERE o.source = s.slug AND o.archived_on IS NULL) AS orders,
            p.published_at
         FROM affiliates.site s JOIN public.affiliates a ON a.id = s.affiliate_id LEFT JOIN affiliates.theme t ON t.id = s.theme_id LEFT JOIN affiliates.snapshot p ON p.affiliate_id = s.affiliate_id
         ORDER BY lower(a.fullname)",
    )
    .fetch_all(&state.db)
    .await?;
    let api = publish::api_address(&state, req).await;
    let mut out = Vec::new();
    for r in rows {
        let pending = publish::pending(&state, r.affiliate_id, &api).await.unwrap_or(true);
        out.push(json!({ "site": r, "pending": pending }));
    }
    Ok(Reply::ok(json!({ "sites": out, "storage": state.storage.configured() })))
}

#[derive(Deserialize)]
struct SiteBody {
    affiliate_id: Option<Uuid>,
    slug: Option<String>,
    status: Option<String>,
    theme_id: Option<i32>,
    pixel_id: Option<String>,
    notes: Option<String>,
    #[serde(flatten)]
    profile: profile::ProfileBody,
}

fn clean_pixel(p: &str) -> Result<String, ApiError> {
    let p = p.trim().to_string();
    if !p.is_empty() && !(p.len() <= 20 && p.chars().all(|c| c.is_ascii_digit())) {
        return Err(ApiError::bad("a pixel id is digits only"));
    }
    Ok(p)
}


#[handler]
async fn create_site(req: &mut Request, depot: &mut Depot) -> Res {
    let state = app(depot).clone();
    let b: SiteBody = req.parse_json().await?;
    let affiliate = b.affiliate_id.ok_or_else(|| ApiError::bad("choose the affiliate"))?;
    let slug = b.slug.unwrap_or_default().trim().to_lowercase();
    if !SLUG.is_match(&slug) {
        return Err(ApiError::bad("the address name is lowercase letters, digits or -, starting with a letter"));
    }
    let mut tx = state.db.begin().await?;
    sqlx::query("INSERT INTO affiliates.site (affiliate_id, slug, whatsapp_phone, theme_id, pixel_id, notes) VALUES ($1,$2,$3,$4,$5,$6)")
        .bind(affiliate)
        .bind(&slug)
        .bind("")
        .bind(b.theme_id)
        .bind(clean_pixel(b.pixel_id.as_deref().unwrap_or(""))?)
        .bind(b.notes.unwrap_or_default().trim())
        .execute(&mut *tx)
        .await
        .map_err(|e| match ApiError::from(e) {
            ApiError::Conflict(_) => ApiError::conflict("that affiliate already has a storefront, or the address name is taken"),
            ApiError::BadRequest(_) => ApiError::not_found("that affiliate doesn't exist"),
            o => o,
        })?;
    // Its orders belong to the affiliate: the slug is one of their sources.
    sqlx::query("UPDATE public.affiliates SET source_list = (SELECT array_agg(DISTINCT x) FROM unnest(coalesce(source_list, '{}') || ARRAY[$2]) x) WHERE id = $1").bind(affiliate).bind(&slug).execute(&mut *tx).await?;
    tx.commit().await?;
    audit::log(&state.db, &auth::principal(depot)?.actor(), "create_storefront", "storefront", &affiliate.to_string(), json!({ "slug": slug })).await;
    Ok(Reply::ok(json!({ "affiliate_id": affiliate, "slug": slug })))
}

#[handler]
async fn show_site(req: &mut Request, depot: &mut Depot) -> Res {
    let state = app(depot).clone();
    let id = site_id(req)?;
    let site = publish::site_by_id(&state.db, id).await?;
    let notes: String = sqlx::query_scalar("SELECT notes FROM affiliates.site WHERE affiliate_id = $1").bind(id).fetch_one(&state.db).await?;
    let domain_rows: Vec<(String, String)> = sqlx::query_as("SELECT host, mode FROM affiliates.domain WHERE affiliate_id = $1 ORDER BY host").bind(id).fetch_all(&state.db).await?;
    let domains: Vec<String> = domain_rows.iter().map(|(h, _)| h.clone()).collect();
    let modes: serde_json::Map<String, Value> = domain_rows.into_iter().map(|(h, m)| (h, json!(m))).collect();
    let prices: Vec<Value> = publish::prices(&state.db, id).await?.into_iter().map(|p| json!({ "product_id": p.product_id, "code": p.code, "name": p.name, "books": p.books, "default": p.default, "markup": p.markup, "price": p.price })).collect();
    let published: Option<chrono::DateTime<chrono::Utc>> = sqlx::query_scalar("SELECT published_at FROM affiliates.snapshot WHERE affiliate_id = $1").bind(id).fetch_optional(&state.db).await?;
    let api = publish::api_address(&state, req).await;
    let pending = publish::pending(&state, id, &api).await.unwrap_or(true);
    let snap = publish::build_snapshot(&state, &site, &api).await?;
    Ok(Reply::ok(json!({
        "affiliate_id": id, "slug": site.slug, "name": site.name, "status": site.status, "phone": site.phone, "theme_id": site.theme_id,
        "pixel_id": site.pixel_id, "notes": notes, "domains": domains, "domain_modes": modes, "edge": crate::edge::edge_info(&state).await, "prices": prices, "published_at": published, "pending": pending,
        "profile": { "display_name": site.display_name, "phone": site.site_phone, "whatsapp_phone": site.whatsapp_phone, "whatsapp_message": site.whatsapp_message, "email": site.email, "address": site.address, "tagline": site.tagline, "about": site.about, "links": site.links },
        "vars": snap.vars, "theme": snap.theme.key,
        "url": state.storage.public_url(&format!("{}{}.json", publish::SITES, site.slug)), "embed": publish::embed_snippet(&state, &site.slug, site.shown_phone()),
        "guide": publish::guide(&state, &site.slug, &site.name, &site.tagline, site.shown_phone(), &api),
    })))
}

/// The store as its page would be built right now (for the dashboard's theme previews).
#[handler]
async fn preview_site(req: &mut Request, depot: &mut Depot) -> Res {
    let state = app(depot).clone();
    let id = site_id(req)?;
    let site = publish::site_by_id(&state.db, id).await?;
    let api = publish::api_address(&state, req).await;
    let mut snap = publish::build_snapshot(&state, &site, &api).await?;
    snap.order_url = String::new();
    snap.hit_url = String::new();
    snap.vars.insert("assets_url".into(), format!("{api}/public/assets/"));
    Ok(Reply::ok(snap))
}

#[handler]
async fn update_site(req: &mut Request, depot: &mut Depot) -> Res {
    let state = app(depot).clone();
    let id = site_id(req)?;
    let b: SiteBody = req.parse_json().await?;
    if let Some(s) = &b.status {
        if !matches!(s.as_str(), "active" | "disabled") {
            return Err(ApiError::bad("status is active or disabled"));
        }
    }
    let px = match &b.pixel_id {
        Some(p) => Some(clean_pixel(p)?),
        None => None,
    };
    let n = sqlx::query(
        "UPDATE affiliates.site SET status = coalesce($2, status), theme_id = coalesce($4, theme_id), pixel_id = coalesce($5, pixel_id), notes = coalesce($6, notes), updated_at = now() WHERE affiliate_id = $1 AND $3::text IS NULL",
    )
    .bind(id)
    .bind(&b.status)
    .bind(None::<String>)
    .bind(b.theme_id)
    .bind(px)
    .bind(b.notes.as_deref().map(str::trim))
    .execute(&state.db)
    .await?
    .rows_affected();
    if n == 0 {
        return Err(ApiError::not_found("that storefront doesn't exist"));
    }
    profile::save(&state.db, id, &b.profile).await?;
    let detail = json!({ "slug": audit::slug_of(&state.db, id).await, "status": b.status, "theme": b.theme_id, "pixel_id": b.pixel_id, "notes": b.notes.is_some(), "details": audit::compact(serde_json::to_value(&b.profile).unwrap_or_default()) });
    audit::log(&state.db, &auth::principal(depot)?.actor(), "update_storefront", "storefront", &id.to_string(), audit::compact(detail)).await;
    Ok(Reply::done())
}

#[derive(Deserialize)]
struct DomainBody {
    host: String,
    mode: Option<String>,
}

#[derive(Deserialize)]
struct ModeBody {
    mode: String,
}

fn clean_mode(m: Option<&str>) -> Result<&'static str, ApiError> {
    match m.map(str::trim) {
        None | Some("") | Some("stub") => Ok("stub"),
        Some("hosted") => Ok("hosted"),
        Some("form") => Ok("form"),
        Some(_) => Err(ApiError::bad("an address shows the store with a pasted snippet (stub), by pointing the domain at us (hosted), or keeps its own page and connects only the order form (form)")),
    }
}

#[handler]
async fn add_domain(req: &mut Request, depot: &mut Depot) -> Res {
    let state = app(depot).clone();
    let id = site_id(req)?;
    let b: DomainBody = req.parse_json().await?;
    let host = rules::normalize_host(&b.host).ok_or_else(|| ApiError::bad("enter a website address like nanyalove.com.ng"))?;
    let mode = clean_mode(b.mode.as_deref())?;
    if let Some(own) = state.cfg.public_url.split("://").nth(1).and_then(|u| rules::normalize_host(u)) {
        if own == host {
            return Err(ApiError::bad("that is this system's own address"));
        }
    }
    sqlx::query("INSERT INTO affiliates.domain (host, affiliate_id, mode) VALUES ($1, $2, $3)").bind(&host).bind(id).bind(mode).execute(&state.db).await.map_err(|e| match ApiError::from(e) {
        ApiError::Conflict(_) => ApiError::conflict("that address already belongs to a storefront"),
        ApiError::BadRequest(_) => ApiError::not_found("that storefront doesn't exist"),
        o => o,
    })?;
    audit::log(&state.db, &auth::principal(depot)?.actor(), "add_domain", "storefront", &id.to_string(), json!({ "slug": audit::slug_of(&state.db, id).await, "host": host, "mode": mode })).await;
    crate::edge::invalidate(&state);
    Ok(Reply::ok(json!({ "host": host, "mode": mode })))
}

#[handler]
async fn remove_domain(req: &mut Request, depot: &mut Depot) -> Res {
    let state = app(depot).clone();
    let id = site_id(req)?;
    let host = req.param::<String>("host").unwrap_or_default().to_lowercase();
    let n = sqlx::query("DELETE FROM affiliates.domain WHERE host = $1 AND affiliate_id = $2").bind(&host).bind(id).execute(&state.db).await?.rows_affected();
    if n == 0 {
        return Err(ApiError::not_found("that address isn't on this storefront"));
    }
    audit::log(&state.db, &auth::principal(depot)?.actor(), "remove_domain", "storefront", &id.to_string(), json!({ "slug": audit::slug_of(&state.db, id).await, "host": host })).await;
    crate::edge::invalidate(&state);
    Ok(Reply::done())
}

/// Switches an address between a pasted snippet and a domain pointed at us.
#[handler]
async fn set_domain_mode(req: &mut Request, depot: &mut Depot) -> Res {
    let state = app(depot).clone();
    let id = site_id(req)?;
    let host = req.param::<String>("host").unwrap_or_default().to_lowercase();
    let b: ModeBody = req.parse_json().await?;
    let mode = clean_mode(Some(&b.mode))?;
    let n = sqlx::query("UPDATE affiliates.domain SET mode = $3 WHERE host = $1 AND affiliate_id = $2").bind(&host).bind(id).bind(mode).execute(&state.db).await?.rows_affected();
    if n == 0 {
        return Err(ApiError::not_found("that address isn't on this storefront"));
    }
    audit::log(&state.db, &auth::principal(depot)?.actor(), "set_domain_mode", "storefront", &id.to_string(), json!({ "slug": audit::slug_of(&state.db, id).await, "host": host, "mode": mode })).await;
    crate::edge::invalidate(&state);
    Ok(Reply::ok(json!({ "host": host, "mode": mode })))
}

/// For each address: how it shows the store and, for one we host, whether its DNS already points here.
pub async fn domain_rows(state: &crate::state::AppState, id: Uuid) -> Result<Vec<Value>, ApiError> {
    let rows: Vec<(String, String)> = sqlx::query_as("SELECT host, mode FROM affiliates.domain WHERE affiliate_id = $1 ORDER BY host").bind(id).fetch_all(&state.db).await?;
    let mut out = Vec::with_capacity(rows.len());
    for (host, mode) in rows {
        let dns = if mode == "hosted" { crate::edge::dns_status(state, &host).await } else { Value::Null };
        out.push(json!({ "host": host, "mode": mode, "dns": dns }));
    }
    Ok(out)
}

#[handler]
async fn domain_status(req: &mut Request, depot: &mut Depot) -> Res {
    let state = app(depot).clone();
    let id = site_id(req)?;
    Ok(Reply::ok(json!({ "domains": domain_rows(&state, id).await?, "edge": crate::edge::edge_info(&state).await })))
}

#[derive(Deserialize)]
struct PricesBody {
    markups: BTreeMap<i32, i64>,
}

#[handler]
async fn set_prices(req: &mut Request, depot: &mut Depot) -> Res {
    let state = app(depot).clone();
    let id = site_id(req)?;
    let b: PricesBody = req.parse_json().await?;
    publish::set_markups(&state.db, id, &b.markups).await?;
    audit::log(&state.db, &auth::principal(depot)?.actor(), "set_markups", "storefront", &id.to_string(), json!({ "slug": audit::slug_of(&state.db, id).await, "markups": b.markups })).await;
    Ok(Reply::done())
}

#[derive(Deserialize, Default)]
struct PublishBody {
    force: Option<bool>,
}

#[handler]
async fn publish_one(req: &mut Request, depot: &mut Depot) -> Res {
    let state = app(depot).clone();
    let id = site_id(req)?;
    let b: PublishBody = req.parse_json().await.unwrap_or_default();
    let api = publish::api_address(&state, req).await;
    publish::publish_assets(&state).await?;
    let r = publish::publish_site(&state, id, &api, b.force.unwrap_or(false)).await?;
    audit::log(&state.db, &auth::principal(depot)?.actor(), "publish_storefront", "storefront", &id.to_string(), json!({ "slug": r.slug, "changed": r.changed })).await;
    Ok(Reply::ok(r))
}

#[handler]
async fn publish_everything(req: &mut Request, depot: &mut Depot) -> Res {
    let state = app(depot).clone();
    let b: PublishBody = req.parse_json().await.unwrap_or_default();
    let api = publish::api_address(&state, req).await;
    let results = publish::publish_all(&state, &api, b.force.unwrap_or(false)).await?;
    let changed = results.iter().filter(|r| r.changed).count();
    audit::log(&state.db, &auth::principal(depot)?.actor(), "publish_all", "storefront", "", json!({ "sites": results.len(), "changed": changed })).await;
    Ok(Reply::ok(json!({ "results": results, "changed": changed })))
}

// ── Website status and performance ──────────────────────────────────────────

fn days_of(req: &Request) -> i32 {
    match req.query::<i32>("days") {
        Some(d) if (1..=365).contains(&d) => d,
        _ => 30,
    }
}

#[handler]
async fn performance(req: &mut Request, depot: &mut Depot) -> Res {
    let state = app(depot).clone();
    Ok(Reply::ok(health::overview(&state.db, days_of(req)).await?))
}

#[handler]
async fn site_performance(req: &mut Request, depot: &mut Depot) -> Res {
    let state = app(depot).clone();
    let id = site_id(req)?;
    let days = days_of(req);
    let site = health::sites(&state.db, days, Some(id)).await?.into_iter().next().ok_or_else(|| ApiError::not_found("that storefront doesn't exist"))?;
    Ok(Reply::ok(json!({ "site": site, "daily": health::daily(&state.db, id, days).await?, "days": days })))
}

/// Visits every address now, instead of waiting for the next round.
#[handler]
async fn check_everything(depot: &mut Depot) -> Res {
    let state = app(depot).clone();
    let n = health::check_all(&state).await?;
    audit::log(&state.db, &auth::principal(depot)?.actor(), "check_websites", "storefront", "", json!({ "checked": n })).await;
    Ok(Reply::ok(json!({ "checked": n })))
}

#[handler]
async fn check_one(req: &mut Request, depot: &mut Depot) -> Res {
    let state = app(depot).clone();
    let id = site_id(req)?;
    let n = health::check_site(&state, id).await?;
    Ok(Reply::ok(json!({ "checked": n })))
}
