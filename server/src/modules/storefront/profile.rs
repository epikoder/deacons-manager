//! The details a store prints through its theme: its name, phone, WhatsApp, email, address,
//! tagline, about text and social links. Set by the office or by the affiliate themselves.

use std::collections::BTreeMap;

use serde::Deserialize;
use sqlx::PgPool;
use uuid::Uuid;

use crate::{error::ApiError, util};

pub const LINK_KEYS: [&str; 7] = ["facebook", "instagram", "tiktok", "youtube", "x", "telegram", "website"];

#[derive(Deserialize, serde::Serialize, Default, Clone)]
pub struct ProfileBody {
    pub display_name: Option<String>,
    pub phone: Option<String>,
    pub whatsapp_phone: Option<String>,
    pub whatsapp_message: Option<String>,
    pub email: Option<String>,
    pub address: Option<String>,
    pub tagline: Option<String>,
    pub about: Option<String>,
    pub links: Option<BTreeMap<String, String>>,
}

fn text(v: &Option<String>, max: usize, what: &str) -> Result<Option<String>, ApiError> {
    match v {
        None => Ok(None),
        Some(s) => {
            let s = s.trim().to_string();
            if s.chars().count() > max {
                return Err(ApiError::bad(format!("{what} can be {max} characters at most")));
            }
            Ok(Some(s))
        }
    }
}

fn phone(v: &Option<String>, what: &str) -> Result<Option<String>, ApiError> {
    match v.as_deref().map(str::trim) {
        None => Ok(None),
        Some("") => Ok(Some(String::new())),
        Some(p) => util::normalize_phone(p).map(Some).ok_or_else(|| ApiError::bad(format!("enter a valid {what}, like 0803 123 4567"))),
    }
}

/// Validates and saves what was sent (fields left out are left alone; an empty value clears it).
pub async fn save(db: &PgPool, affiliate: Uuid, b: &ProfileBody) -> Result<(), ApiError> {
    let email = match text(&b.email, 120, "the email")? {
        Some(e) if !e.is_empty() && !util::valid_email(&e.to_lowercase()) => return Err(ApiError::bad("that email address doesn't look right")),
        e => e.map(|e| e.to_lowercase()),
    };
    let links = match &b.links {
        None => None,
        Some(m) => {
            let mut out = serde_json::Map::new();
            for (k, v) in m {
                if !LINK_KEYS.contains(&k.as_str()) {
                    return Err(ApiError::bad(format!("{k} isn't a link a store can have")));
                }
                let v = v.trim();
                if v.is_empty() {
                    continue;
                }
                if !(v.starts_with("https://") || v.starts_with("http://")) || v.len() > 200 || v.contains(char::is_whitespace) {
                    return Err(ApiError::bad(format!("the {k} link must start with https://")));
                }
                out.insert(k.clone(), serde_json::json!(v));
            }
            Some(serde_json::Value::Object(out))
        }
    };
    let n = sqlx::query(
        "UPDATE affiliates.site SET display_name = coalesce($2, display_name), phone = coalesce($3, phone), whatsapp_phone = coalesce($4, whatsapp_phone), whatsapp_message = coalesce($5, whatsapp_message),
            email = coalesce($6, email), address = coalesce($7, address), tagline = coalesce($8, tagline), about = coalesce($9, about), links = coalesce($10, links), updated_at = now()
         WHERE affiliate_id = $1",
    )
    .bind(affiliate)
    .bind(text(&b.display_name, 80, "the name")?)
    .bind(phone(&b.phone, "phone number")?)
    .bind(phone(&b.whatsapp_phone, "WhatsApp number")?)
    .bind(text(&b.whatsapp_message, 300, "the WhatsApp message")?)
    .bind(email)
    .bind(text(&b.address, 200, "the address")?)
    .bind(text(&b.tagline, 120, "the tagline")?)
    .bind(text(&b.about, 600, "the about text")?)
    .bind(links)
    .execute(db)
    .await?
    .rows_affected();
    if n == 0 {
        return Err(ApiError::not_found("that storefront doesn't exist"));
    }
    Ok(())
}
