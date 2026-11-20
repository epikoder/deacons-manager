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

/// One bundle a customer picked. A page can send the plain code (`"jamb"`), a code with the stream the
/// student is in (`{ "product": "jamb", "stream": "science" }`), or the pair joined with a dash (`"jamb-science"`).
#[derive(Deserialize)]
#[serde(untagged)]
enum Pick {
    Id(String),
    Full { product: String, stream: Option<String> },
}

#[derive(Deserialize)]
struct NewOrder {
    site: String,
    /// One bundle (the built-in order form sends this)...
    product: Option<String>,
    stream: Option<String>,
    /// ...or several, which together make one order (a parent ordering for more than one child gets one number)...
    bundles: Option<Vec<Pick>>,
    /// ...unless the page asks for one order per bundle.
    separate: Option<bool>,
    full_name: String,
    phone: String,
    email: Option<String>,
    state: String,
    address: String,
    /// A hidden field real people leave empty.
    website: Option<String>,
}

const STREAMS: [&str; 3] = ["science", "art", "commercial"];
const MAX_BUNDLES: usize = 6;

fn new_ref() -> String {
    const ALPHABET: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";
    let mut rng = rand::rng();
    let tail: String = (0..4).map(|_| ALPHABET[rng.random_range(0..ALPHABET.len())] as char).collect();
    format!("AF{}-{tail}", chrono::Utc::now().format("%y%m"))
}

/// The name an order carries for a bundle: the product's own ("Jamb Science") with the student's stream in place of "Science".
fn item_name(item: &str, stream: Option<&str>) -> String {
    let Some(st) = stream else { return item.to_string() };
    let mut title = st.to_string();
    if let Some(c) = title.get_mut(0..1) {
        c.make_ascii_uppercase();
    }
    match item.strip_suffix(" Science") {
        Some(base) => format!("{base} {title}"),
        None => format!("{item} {title}"),
    }
}

fn picks_of(b: &NewOrder) -> Result<Vec<(String, Option<&'static str>)>, ApiError> {
    let mut raw: Vec<(String, Option<String>)> = Vec::new();
    for p in b.bundles.as_deref().unwrap_or_default() {
        match p {
            Pick::Id(id) => match id.trim().to_lowercase().split_once('-') {
                Some((c, st)) => raw.push((c.to_string(), Some(st.to_string()))),
                None => raw.push((id.trim().to_lowercase(), None)),
            },
            Pick::Full { product, stream } => raw.push((product.trim().to_lowercase(), stream.clone())),
        }
    }
    if let Some(p) = &b.product {
        raw.push((p.trim().to_lowercase(), b.stream.clone()));
    }
    if raw.is_empty() {
        return Err(ApiError::bad("choose a bundle"));
    }
    if raw.len() > MAX_BUNDLES {
        return Err(ApiError::bad(format!("an order can hold {MAX_BUNDLES} bundles at most")));
    }
    raw.into_iter()
        .map(|(code, stream)| {
            let st = match stream.as_deref().map(|s| s.trim().to_lowercase()).filter(|s| !s.is_empty()) {
                None => None,
                Some(s) => Some(STREAMS.iter().copied().find(|k| *k == s).ok_or_else(|| ApiError::bad("the stream is science, art or commercial"))?),
            };
            Ok((code, st))
        })
        .collect()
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
        return Ok(Reply::ok(json!({ "ref": "AF-OK", "refs": ["AF-OK"], "orders": [], "amount": 0 })));
    }
    let host = req.headers().get("origin").and_then(|v| v.to_str().ok()).and_then(rules::normalize_host).unwrap_or_default();
    place(&state, b, &host).await
}

async fn place(state: &AppState, b: NewOrder, host: &str) -> Res {
    let site = publish::site_by_slug(&state.db, &b.site.trim().to_lowercase()).await.ok().filter(|s| s.status == "active").ok_or_else(|| ApiError::not_found("this store isn't taking orders"))?;
    let name = b.full_name.trim().to_string();
    let address = b.address.trim().to_string();
    let email = b.email.clone().unwrap_or_default().trim().to_lowercase();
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
    let picks = picks_of(&b)?;
    let prices = publish::prices(&state.db, site.affiliate_id).await?;
    let rate = settings::get_i64(&state.db, "office_rate", 10).await;

    // What was picked, with each bundle's price and name as the order will carry them.
    struct Line {
        code: String,
        stream: Option<&'static str>,
        product_id: i32,
        product_name: String,
        item: String,
        books: serde_json::Value,
        price: i64,
        default: i64,
        markup: i64,
    }
    let mut lines: Vec<Line> = Vec::new();
    for (code, stream) in &picks {
        let price = prices.iter().find(|p| p.code == *code).ok_or_else(|| ApiError::bad("choose a bundle"))?;
        let (item, books): (String, serde_json::Value) = sqlx::query_as("SELECT item, books_config FROM affiliates.product WHERE id = $1").bind(price.product_id).fetch_one(&state.db).await?;
        lines.push(Line { code: code.clone(), stream: *stream, product_id: price.product_id, product_name: price.name.clone(), item: item_name(&item, *stream), books, price: price.price, default: price.default, markup: price.markup });
    }

    // One order for everything picked (a parent ordering for two children gets one number and one delivery), or, when the
    // page asks for it, one order per bundle. Placed together or not at all.
    let groups: Vec<&[Line]> = if b.separate.unwrap_or(false) { lines.chunks(1).collect() } else { vec![&lines[..]] };
    let mut tx = state.db.begin().await?;
    let mut made: Vec<serde_json::Value> = Vec::new();
    let mut total = 0i64;
    for g in groups {
        let item = g.iter().map(|l| l.item.as_str()).collect::<Vec<_>>().join(" + ");
        let amount: i64 = g.iter().map(|l| l.price).sum();
        let office: i64 = g.iter().map(|l| rules::office_charge(l.default, rate)).sum();
        let books = if g.len() == 1 { g[0].books.clone() } else { json!({}) };
        let mut order_ref = new_ref();
        for _ in 0..5 {
            let taken: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM public.orders WHERE source = $1 AND id = $2)").bind(&site.slug).bind(&order_ref).fetch_one(&mut *tx).await?;
            if !taken {
                break;
            }
            order_ref = new_ref();
        }
        let id: Uuid = sqlx::query_scalar(
            "INSERT INTO public.orders (id, source, email, fullname, phone, item, order_amount, address, state, delivery_status, office_charge, books)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,'pending',$10,$11::json) RETURNING _id",
        )
        .bind(&order_ref)
        .bind(&site.slug)
        .bind(&email)
        .bind(&name)
        .bind(&phone)
        .bind(&item)
        .bind(amount as i32)
        .bind(&address)
        .bind(st)
        .bind(office as i32)
        .bind(books.to_string())
        .fetch_one(&mut *tx)
        .await?;
        sqlx::query("INSERT INTO affiliates.order_meta (order_id, product_id, base_price, markup, source_host) VALUES ($1,$2,$3,$4,$5)")
            .bind(id)
            .bind(g[0].product_id)
            .bind(g.iter().map(|l| l.default).sum::<i64>() as i32)
            .bind(g.iter().map(|l| l.markup).sum::<i64>() as i32)
            .bind(host)
            .execute(&mut *tx)
            .await?;
        total += amount;
        let bundles: Vec<serde_json::Value> = g.iter().map(|l| json!({ "product": l.code, "stream": l.stream, "product_name": l.product_name, "item": l.item, "amount": l.price })).collect();
        made.push(json!({ "ref": order_ref, "item": item, "amount": amount, "bundles": bundles }));
    }
    tx.commit().await?;
    for o in &made {
        crate::audit::log(&state.db, &crate::audit::Actor::storefront(&site.slug), "place_order", "order", o["ref"].as_str().unwrap_or(""), json!({ "item": o["item"], "amount": o["amount"], "state": st, "host": host })).await;
    }
    // The customer sees their order, never the affiliate's costs.
    let refs: Vec<&str> = made.iter().filter_map(|o| o["ref"].as_str()).collect();
    Ok(Reply::ok(json!({
        "ref": refs[0], "refs": refs, "orders": made, "amount": total,
        "item": made[0]["item"], "product_name": made[0]["bundles"].as_array().map(|b| b.iter().filter_map(|x| x["product_name"].as_str()).collect::<Vec<_>>().join(" + ")).unwrap_or_default(), "full_name": name, "phone": phone,
    })))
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
        "form.js" => ("application/javascript; charset=utf-8", publish::form_js().as_bytes().to_vec()),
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

#[cfg(test)]
mod tests {
    use super::*;

    fn order(json: serde_json::Value) -> NewOrder {
        let mut v = json!({ "site": "x", "full_name": "A B", "phone": "08031234567", "state": "Lagos", "address": "1 Some Street" });
        v.as_object_mut().unwrap().extend(json.as_object().unwrap().clone());
        serde_json::from_value(v).unwrap()
    }

    #[test]
    fn stream_replaces_science_in_the_item_name() {
        assert_eq!(item_name("Jamb Science", Some("art")), "Jamb Art");
        assert_eq!(item_name("Jamb & Waec Science", Some("commercial")), "Jamb & Waec Commercial");
        assert_eq!(item_name("Jamb Science", None), "Jamb Science");
        assert_eq!(item_name("Waec", Some("art")), "Waec Art");
    }

    #[test]
    fn bundles_come_as_codes_pairs_or_objects() {
        let b = order(json!({ "bundles": ["jamb-science", { "product": "both", "stream": "Art" }, "waec"] }));
        let p = picks_of(&b).unwrap();
        assert_eq!(p, vec![("jamb".to_string(), Some("science")), ("both".to_string(), Some("art")), ("waec".to_string(), None)]);
        let single = picks_of(&order(json!({ "product": "jamb", "stream": "commercial" }))).unwrap();
        assert_eq!(single, vec![("jamb".to_string(), Some("commercial"))]);
    }

    #[test]
    fn bad_picks_are_refused() {
        assert!(picks_of(&order(json!({}))).is_err());
        assert!(picks_of(&order(json!({ "bundles": ["jamb-physics"] }))).is_err());
        assert!(picks_of(&order(json!({ "bundles": ["a", "b", "c", "d", "e", "f", "g"] }))).is_err());
    }
}
