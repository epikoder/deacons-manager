//! Domain-only storefronts. An affiliate can point their domain (a CNAME, or an A record) at this system
//! instead of pasting a snippet into their own hosting. Requests that arrive for such a domain are answered
//! here with the page shell, which loads the store exactly as the pasted snippet would; every other request
//! goes to the API as usual.
//!
//! TLS is the proxy's job (see docker/Caddyfile): it asks `/public/domain-check` before getting a
//! certificate, so only registered domains ever get one.

use std::{
    collections::{HashMap, HashSet},
    net::IpAddr,
    time::{Duration, Instant},
};

use salvo::{
    http::{header, Method, StatusCode},
    prelude::*,
};
use serde_json::{json, Value};

use crate::{
    modules::{settings, storefront::publish},
    rules,
    state::{app, AppState},
};

#[derive(Clone)]
pub struct HostedSite {
    pub slug: String,
    pub name: String,
    pub tagline: String,
    pub phone: String,
}

/// The domains served by this system (host -> store), kept in memory and reloaded when they change.
#[derive(Default)]
pub struct HostedCache {
    loaded: Option<Instant>,
    stale: bool,
    map: HashMap<String, HostedSite>,
}

/// Call after a domain is added, removed or switched, so the change is served at once.
pub fn invalidate(state: &AppState) {
    state.hosted.lock().unwrap().stale = true;
}

/// The store a host belongs to, when it is one of the domains pointed at this system.
pub async fn lookup(state: &AppState, host: &str) -> Option<HostedSite> {
    let fresh = {
        let c = state.hosted.lock().unwrap();
        !c.stale && c.loaded.is_some_and(|t| t.elapsed() < Duration::from_secs(30))
    };
    if !fresh {
        let rows: Vec<(String, String, String, String, String)> = sqlx::query_as(
            "SELECT d.host, s.slug, coalesce(nullif(s.display_name, ''), a.fullname), s.tagline, coalesce(nullif(s.phone, ''), a.phone)
             FROM affiliates.domain d
             JOIN affiliates.site s ON s.affiliate_id = d.affiliate_id
             JOIN public.affiliates a ON a.id = d.affiliate_id
             WHERE d.mode = 'hosted'",
        )
        .fetch_all(&state.db)
        .await
        .unwrap_or_default();
        let mut c = state.hosted.lock().unwrap();
        c.map = rows.into_iter().map(|(h, slug, name, tagline, phone)| (h, HostedSite { slug, name, tagline, phone })).collect();
        c.loaded = Some(Instant::now());
        c.stale = false;
    }
    state.hosted.lock().unwrap().map.get(host).cloned()
}

fn request_host(req: &Request) -> Option<String> {
    let h = req.headers().get("x-forwarded-host").or_else(|| req.headers().get(header::HOST)).and_then(|v| v.to_str().ok())?;
    rules::normalize_host(h.split(',').next().unwrap_or(h))
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\'', "&#39;")
}

/// The page a hosted domain serves: a title and description for search and sharing, a fallback phone
/// number, and the loader that draws the store.
fn shell(state: &AppState, site: &HostedSite, host: &str, path: &str) -> Option<String> {
    if !state.storage.configured() {
        return None;
    }
    let loader = state.storage.public_url(&format!("{}loader.js", publish::ASSETS));
    let fallback = match crate::util::normalize_phone(&site.phone) {
        Some(p) => format!("Call or WhatsApp <a href=\"tel:{p}\">{p}</a> to order."),
        None => "Please try again in a moment.".to_string(),
    };
    let thanks = path.trim_end_matches('/') == "/thank-you";
    let title = if thanks { format!("Thank you | {}", site.name) } else { site.name.clone() };
    let url = format!("https://{host}{}", if thanks { "/thank-you" } else { "/" });
    Some(format!(
        "<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\">{head}<style>html,body{{margin:0}}</style></head><body><div id=\"prep50-store\"><p style=\"font:16px system-ui,sans-serif;text-align:center;padding:48px 16px\">{name}: {fallback}</p></div><script src=\"{loader}\" data-site=\"{slug}\" async></script></body></html>",
        head = publish::share_head(state, &site.name, &site.tagline, &title, Some(&url)),
        name = esc(&site.name),
        loader = esc(&loader),
        slug = esc(&site.slug),
    ))
}

/// Answers requests for domains pointed at this system; passes everything else on.
#[handler]
pub async fn gate(req: &mut Request, depot: &mut Depot, res: &mut Response, ctrl: &mut FlowCtrl) {
    let Some(host) = request_host(req) else { return };
    let state = app(depot).clone();
    let Some(site) = lookup(&state, &host).await else { return };
    ctrl.skip_rest();
    let method = req.method().clone();
    if method != Method::GET && method != Method::HEAD {
        res.status_code(StatusCode::METHOD_NOT_ALLOWED);
        return;
    }
    let path = req.uri().path().to_string();
    let path = path.as_str();
    if path == "/favicon.ico" || path == "/favicon.png" {
        if state.storage.configured() {
            res.render(salvo::writing::Redirect::found(publish::favicon_url(&state)));
        } else {
            res.status_code(StatusCode::NOT_FOUND);
        }
        return;
    }
    if path == "/robots.txt" {
        let _ = res.add_header(header::CONTENT_TYPE, "text/plain; charset=utf-8", true);
        res.status_code(StatusCode::OK);
        let _ = res.write_body("User-agent: *\nAllow: /\n");
        return;
    }
    if path == "/health" {
        res.status_code(StatusCode::OK);
        let _ = res.write_body("ok");
        return;
    }
    match shell(&state, &site, &host, &path) {
        Some(html) => {
            let _ = res.add_header(header::CONTENT_TYPE, "text/html; charset=utf-8", true);
            let _ = res.add_header(header::CACHE_CONTROL, "public, max-age=60", true);
            res.status_code(StatusCode::OK);
            if method == Method::GET {
                let _ = res.write_body(html);
            }
        }
        None => {
            res.status_code(StatusCode::SERVICE_UNAVAILABLE);
            let _ = res.write_body("This store isn't published yet.");
        }
    }
}

/// The proxy asks this before getting a certificate for a domain: 200 only for a registered domain.
#[handler]
pub async fn domain_check(req: &mut Request, depot: &mut Depot, res: &mut Response) {
    let state = app(depot).clone();
    let domain = req.query::<String>("domain").unwrap_or_default();
    if !state.allow(&format!("domain-check:{}", crate::util::client_ip(req)), 120, Duration::from_secs(60)) {
        res.status_code(StatusCode::TOO_MANY_REQUESTS);
        return;
    }
    let found = match rules::normalize_host(&domain) {
        Some(h) => lookup(&state, &h).await.is_some(),
        None => false,
    };
    res.status_code(if found { StatusCode::OK } else { StatusCode::NOT_FOUND });
}

/// Where an address must point, as the office has set it in Settings.
pub async fn edge_info(state: &AppState) -> Value {
    json!({ "host": settings::get_string(&state.db, "edge_host").await, "ip": settings::get_string(&state.db, "edge_ip").await })
}

async fn resolve(host: &str) -> HashSet<IpAddr> {
    match tokio::time::timeout(Duration::from_secs(4), tokio::net::lookup_host((host, 443u16))).await {
        Ok(Ok(addrs)) => addrs.map(|a| a.ip()).collect(),
        _ => HashSet::new(),
    }
}

/// Whether a domain already points at this system: `connected`, `elsewhere` (it resolves, but not here),
/// `none` (it doesn't resolve yet) or `unconfigured` (the office hasn't said where to point it).
pub async fn dns_status(state: &AppState, host: &str) -> Value {
    let edge = edge_info(state).await;
    let edge_host = edge["host"].as_str().unwrap_or("").to_string();
    let mut want: HashSet<IpAddr> = edge["ip"].as_str().and_then(|s| s.trim().parse().ok()).into_iter().collect();
    if !edge_host.is_empty() {
        want.extend(resolve(&edge_host).await);
    }
    let got = resolve(host).await;
    let st = if want.is_empty() && edge_host.is_empty() && edge["ip"].as_str().unwrap_or("").is_empty() {
        "unconfigured"
    } else if got.is_empty() {
        "none"
    } else if got.iter().any(|a| want.contains(a)) {
        "connected"
    } else {
        "elsewhere"
    };
    let mut ips: Vec<String> = got.iter().map(|a| a.to_string()).collect();
    ips.sort();
    json!({ "host": host, "state": st, "resolves_to": ips })
}
