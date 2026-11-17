//! Open to the world (storefront pages call these from any domain): a
//! storefront's data and placing an order. Orders are limited per client, the
//! price always comes from the database, and a filled-in hidden field (a bot)
//! is quietly ignored.

use std::time::Duration;

use rand::Rng;
use salvo::prelude::*;
use serde::Deserialize;
use serde_json::json;
use uuid::Uuid;

use crate::{
    error::{ApiError, Reply, Res},
    modules::{settings, storefront::publish},
    rules,
    state::{app, AppState},
    util,
};

pub fn router() -> Router {
    Router::new().push(Router::with_path("site/{slug}").get(show_site)).push(Router::with_path("orders").post(place_order))
        .push(Router::with_path("hit").post(hit))
        .push(Router::with_path("domain-check").get(crate::edge::domain_check))
        .push(Router::with_path("assets/{**rest}").get(asset))
        .push(crate::modules::payments::public_router())
}

#[handler]
async fn show_site(req: &mut Request, depot: &mut Depot, res: &mut Response) -> Res {
    let state = app(depot).clone();
    let slug = req.param::<String>("slug").unwrap_or_default().to_lowercase();
    let row = publish::site_by_slug(&state.db, &slug).await?;
    let api = publish::api_address(&state, req).await;
    let mut snap = publish::build_snapshot(&state, &row, &api).await?;
    snap.updated_at = chrono::Utc::now().to_rfc3339();
    let _ = res.add_header("cache-control", "public, max-age=60", true);
    Ok(Reply::ok(snap))
}

#[derive(Deserialize)]
struct NewOrder {
    site: String,
    product: String,
    full_name: String,
    phone: String,
    email: Option<String>,
    state: String,
    address: String,
    /// A hidden field real people leave empty.
    website: Option<String>,
}

fn new_ref() -> String {
    const ALPHABET: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";
    let mut rng = rand::rng();
    let tail: String = (0..4).map(|_| ALPHABET[rng.random_range(0..ALPHABET.len())] as char).collect();
    format!("AF{}-{tail}", chrono::Utc::now().format("%y%m"))
}


#[handler]
async fn place_order(req: &mut Request, depot: &mut Depot) -> Res {
    let state = app(depot).clone();
    let b: NewOrder = req.parse_json().await.map_err(|_| ApiError::bad("the request couldn't be read"))?;
    if !state.allow(&format!("order:{}", util::client_ip(req)), 8, Duration::from_secs(600)) {
        return Err(ApiError::TooMany("too many orders from this connection, please try again in a few minutes".into()));
    }
    if b.website.as_deref().map(|w| !w.trim().is_empty()).unwrap_or(false) {
        // Pretend, so a bot learns nothing.
        return Ok(Reply::ok(json!({ "ref": "AF-OK" })));
    }
    let host = req.headers().get("origin").and_then(|v| v.to_str().ok()).and_then(rules::normalize_host).unwrap_or_default();
    place(&state, b, &host).await
}

async fn place(state: &AppState, b: NewOrder, host: &str) -> Res {
    let site = publish::site_by_slug(&state.db, &b.site.trim().to_lowercase()).await.ok().filter(|s| s.status == "active").ok_or_else(|| ApiError::not_found("this store isn't taking orders"))?;
    let name = b.full_name.trim().to_string();
    let address = b.address.trim().to_string();
    let email = b.email.unwrap_or_default().trim().to_lowercase();
    if name.chars().count() < 3 || name.len() > 120 {
        return Err(ApiError::bad("enter your full name"));
    }
    let phone = util::normalize_phone(&b.phone).ok_or_else(|| ApiError::bad("enter a valid phone number, like 0803 123 4567"))?;
    if !email.is_empty() && !util::valid_email(&email) {
        return Err(ApiError::bad("that email address doesn't look right"));
    }
    let st = rules::canonical_state(&b.state).ok_or_else(|| ApiError::bad("choose your state"))?;
    if address.chars().count() < 6 || address.len() > 300 {
        return Err(ApiError::bad("enter the address the books should be delivered to"));
    }
    let code = b.product.trim().to_lowercase();
    let price = publish::prices(&state.db, site.affiliate_id).await?.into_iter().find(|p| p.code == code).ok_or_else(|| ApiError::bad("choose a bundle"))?;
    let (item, books): (String, serde_json::Value) = sqlx::query_as("SELECT item, books_config FROM affiliates.product WHERE id = $1").bind(price.product_id).fetch_one(&state.db).await?;
    let rate = settings::get_i64(&state.db, "office_rate", 10).await;
    let office = rules::office_charge(price.default, rate);

    for _ in 0..5 {
        let order_ref = new_ref();
        let mut tx = state.db.begin().await?;
        let inserted: Result<Uuid, sqlx::Error> = sqlx::query_scalar(
            "INSERT INTO public.orders (id, source, email, fullname, phone, item, order_amount, address, state, delivery_status, office_charge, books)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,'pending',$10,$11::json) RETURNING _id",
        )
        .bind(&order_ref)
        .bind(&site.slug)
        .bind(&email)
        .bind(&name)
        .bind(&phone)
        .bind(&item)
        .bind(price.price as i32)
        .bind(&address)
        .bind(st)
        .bind(office as i32)
        .bind(books.to_string())
        .fetch_one(&mut *tx)
        .await;
        match inserted {
            Ok(id) => {
                sqlx::query("INSERT INTO affiliates.order_meta (order_id, product_id, base_price, markup, source_host) VALUES ($1,$2,$3,$4,$5)")
                    .bind(id)
                    .bind(price.product_id)
                    .bind(price.default as i32)
                    .bind(price.markup as i32)
                    .bind(host)
                    .execute(&mut *tx)
                    .await?;
                tx.commit().await?;
                crate::audit::log(&state.db, &crate::audit::Actor::storefront(&site.slug), "place_order", "order", &order_ref, json!({ "product": price.name, "amount": price.price, "state": st, "host": host })).await;
                // The customer sees their order, never the affiliate's costs.
                return Ok(Reply::ok(json!({ "ref": order_ref, "product_name": price.name, "amount": price.price, "full_name": name, "phone": phone })));
            }
            Err(e) if e.as_database_error().and_then(|d| d.code()).as_deref() == Some("23505") => continue,
            Err(e) => return Err(e.into()),
        }
    }
    Err(ApiError::Internal("couldn't number the order, please try again".into()))
}

/// A storefront page announcing it was loaded. Sent as plain text (a beacon),
/// so it needs no preflight; counted a few times per visitor at most, and
/// always answered the same way.
#[handler]
async fn hit(req: &mut Request, depot: &mut Depot) -> Res {
    let state = app(depot).clone();
    #[derive(Deserialize)]
    struct Hit {
        site: String,
    }
    let slug = match req.payload().await {
        Ok(b) => serde_json::from_slice::<Hit>(b).ok().map(|h| h.site.trim().to_lowercase()),
        Err(_) => None,
    };
    if let Some(slug) = slug.filter(|s| !s.is_empty() && s.len() <= 40) {
        if state.allow(&format!("hit:{}:{slug}", util::client_ip(req)), 3, Duration::from_secs(1800)) {
            let _ = crate::modules::health::count_view(&state.db, &slug).await;
        }
    }
    Ok(Reply::done())
}

/// The storefront loader, script, style and the built-in pictures, straight from the server (the
/// dashboard's previews use these; published stores read the copies in the bucket).
#[handler]
async fn asset(req: &mut Request, depot: &mut Depot, res: &mut Response) {
    let name = req.param::<String>("rest").unwrap_or_default();
    let (ct, body): (&str, Vec<u8>) = match name.as_str() {
        "loader.js" => ("application/javascript; charset=utf-8", publish::loader_js().as_bytes().to_vec()),
        "store.js" => ("application/javascript; charset=utf-8", publish::store_js().as_bytes().to_vec()),
        "store.css" => ("text/css; charset=utf-8", publish::store_css().as_bytes().to_vec()),
        n if n.starts_with("themes/") => {
            let mut parts = n["themes/".len()..].splitn(2, '/');
            let id = parts.next().and_then(|i| i.parse::<i32>().ok());
            let path = parts.next().unwrap_or("");
            let row: Option<(String, Vec<u8>)> = match id {
                Some(id) => sqlx::query_as("SELECT content_type, bytes FROM affiliates.theme_asset WHERE theme_id = $1 AND path = $2").bind(id).bind(path).fetch_optional(&app(depot).db).await.ok().flatten(),
                None => None,
            };
            match row {
                Some((ct, b)) => {
                    let _ = res.add_header("content-type", ct, true);
                    let _ = res.add_header("cache-control", "public, max-age=300", true);
                    let _ = res.add_header("x-content-type-options", "nosniff", true);
                    let _ = res.write_body(b);
                    return;
                }
                None => {
                    res.status_code(salvo::http::StatusCode::NOT_FOUND);
                    return;
                }
            }
        }
        n => match n.strip_prefix("img/").and_then(super::storefront::images::find) {
            Some(b) => ("image/jpeg", b.to_vec()),
            None => match n.strip_prefix("docs/").and_then(super::storefront::images::find_doc) {
                Some(b) => ("application/pdf", b.to_vec()),
                None => {
                    res.status_code(salvo::http::StatusCode::NOT_FOUND);
                    return;
                }
            },
        },
    };
    let _ = res.add_header("content-type", ct, true);
    let _ = res.add_header("cache-control", "public, max-age=300", true);
    let _ = res.write_body(body);
}
