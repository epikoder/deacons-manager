//! Themes are complete designs: an HTML template, its CSS and a font, drawn with the store's own
//! details through placeholders such as `{{phone}}` or `{{whatsapp_link}}`.
//!
//! The template language is small on purpose:
//!   `{{name}}`                     a value, always HTML-escaped
//!   `{{#if phone}}…{{else}}…{{/if}}`  shown when the value isn't empty
//!   `{{#each products}}…{{/each}}`  once per bundle on sale (`{{code}}`, `{{name}}`, `{{price_text}}`…)
//!   `{{order_form}}`               the order form (it handles the order itself)
//!   `data-p50-choose="{{code}}"`   on a link or button: picks that bundle and jumps to the form
//! No scripts, frames or forms: a theme can't run code on an affiliate's site.

use regex::Regex;
use serde::Serialize;
use std::sync::LazyLock;

pub struct Var {
    pub name: &'static str,
    pub help: &'static str,
    pub example: &'static str,
}

pub const VARIABLES: &[Var] = &[
    Var { name: "name", help: "The store's name (the affiliate's name unless the store sets its own)", example: "Nanya Love Books" },
    Var { name: "tagline", help: "A short line under the name", example: "Books that get you through JAMB" },
    Var { name: "about", help: "A few sentences about the store", example: "We have sold Prep50 books since 2022." },
    Var { name: "phone", help: "The phone number to show", example: "08055501001" },
    Var { name: "call_link", help: "A tap-to-call link for the phone (use in href)", example: "tel:08055501001" },
    Var { name: "whatsapp_number", help: "The WhatsApp number with country code, digits only", example: "2348055501001" },
    Var { name: "whatsapp_link", help: "A link that opens a WhatsApp chat with the store (use in href); empty when there is no number", example: "https://wa.me/2348055501001?text=Hello" },
    Var { name: "office_phone", help: "The office's own phone number (set once in Settings); use it where the page says who will call", example: "07039917822" },
    Var { name: "office_call_link", help: "A tap-to-call link for the office number (use in href)", example: "tel:07039917822" },
    Var { name: "whatsapp_group_link", help: "The WhatsApp group everyone can join (set once by the office)", example: "https://chat.whatsapp.com/…" },
    Var { name: "email", help: "The store's email address", example: "hello@example.com" },
    Var { name: "email_link", help: "A mailto link for the email (use in href)", example: "mailto:hello@example.com" },
    Var { name: "address", help: "The store's address", example: "12 Market Road, Onitsha" },
    Var { name: "facebook", help: "Facebook page link", example: "https://facebook.com/…" },
    Var { name: "instagram", help: "Instagram link", example: "https://instagram.com/…" },
    Var { name: "tiktok", help: "TikTok link", example: "https://tiktok.com/@…" },
    Var { name: "youtube", help: "YouTube link", example: "https://youtube.com/@…" },
    Var { name: "x", help: "X (Twitter) link", example: "https://x.com/…" },
    Var { name: "telegram", help: "Telegram link", example: "https://t.me/…" },
    Var { name: "website", help: "The store's own website", example: "https://example.com" },
    Var { name: "year", help: "The current year", example: "2026" },
    Var { name: "assets_url", help: "Where the built-in pictures live: {{assets_url}}img/back_3.jpg", example: "https://…/deacons/affiliates/v1/" },
    Var { name: "theme_url", help: "Where this theme's own files live (pictures, fonts): {{theme_url}}img/hero.jpg", example: "https://…/deacons/affiliates/themes/7/" },
    Var { name: "bundle_count", help: "How many bundles are on sale", example: "3" },
    Var { name: "cheapest_price_text", help: "The lowest bundle price", example: "₦15,000" },
    Var { name: "price_<code>", help: "The price of a bundle, by its code: price_jamb, price_waec, price_both", example: "₦17,500" },
    Var { name: "name_<code>", help: "The name of a bundle, by its code: name_jamb", example: "JAMB Bundle" },
    Var { name: "price_both_separately", help: "price_jamb + price_waec, for “instead of …” lines", example: "₦37,500" },
    Var { name: "price_both_saving", help: "How much the combined bundle saves", example: "₦7,500" },
    Var { name: "order_ref", help: "Thank-you page only: the order number, e.g. AF2611-6AGY", example: "AF2611-6AGY" },
    Var { name: "order_first_name", help: "Thank-you page only: the customer's first name", example: "Ada" },
    Var { name: "order_product", help: "Thank-you page only: the bundle that was ordered", example: "WAEC Bundle" },
    Var { name: "order_amount_text", help: "Thank-you page only: what the order comes to", example: "₦23,000" },
    Var { name: "order_phone", help: "Thank-you page only: the phone number the customer gave", example: "08031234567" },
    Var { name: "order_form", help: "The order form. Put it where the form should appear", example: "(the form)" },
];

pub const ITEM_VARS: &[(&str, &str)] = &[
    ("code", "The bundle's code"),
    ("name", "The bundle's name"),
    ("exam", "jamb, waec or both"),
    ("books", "How many books"),
    ("price", "The price as a number"),
    ("price_text", "The price as ₦17,500"),
    ("number", "1, 2, 3…"),
];

fn known_global(n: &str) -> bool {
    VARIABLES.iter().any(|v| v.name == n) || ((n.starts_with("price_") || n.starts_with("name_")) && n.len() > 5 && !ITEM_VARS.iter().any(|v| v.0 == n))
}

static TAG: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\{\{\s*(?:(#if|#each)\s+([a-z0-9_]+)|(/if|/each|else)|([a-z0-9_]+))\s*\}\}").unwrap());
static FORBIDDEN_TAG: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)<\s*(script|iframe|object|embed|form|link|meta|base|style|input|textarea|select|frame|frameset|applet)\b").unwrap());
static EVENT_ATTR: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)[\s/\x22'`]on[a-z]+\s*=").unwrap());
static BAD_URL: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)(javascript|vbscript)\s*:|data\s*:\s*text|srcdoc\s*=").unwrap());
static BAD_CSS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)@import|expression\s*\(|javascript\s*:|-moz-binding|behavior\s*:|</style").unwrap());

const MAX: usize = 80_000;

/// Checks a template and its CSS. The message names the problem in the author's words.
pub fn validate(html: &str, css: &str, font_url: &str) -> Result<(), String> {
    check(html, css, font_url, true)
}

/// The thank-you page: the same rules, but it has no order form (an empty one means “no thank-you page”).
pub fn validate_thanks(html: &str, css: &str) -> Result<(), String> {
    if html.trim().is_empty() {
        return if css.trim().is_empty() { Ok(()) } else { Err("the thank-you page has CSS but no template".into()) };
    }
    check(html, css, "", false)
}

fn check(html: &str, css: &str, font_url: &str, need_form: bool) -> Result<(), String> {
    if html.trim().is_empty() {
        return Err("the template is empty".into());
    }
    if html.len() > MAX || css.len() > MAX {
        return Err("the template and the CSS can each be 80 KB at most".into());
    }
    if let Some(m) = FORBIDDEN_TAG.find(html) {
        return Err(format!("{} isn't allowed in a theme (no scripts, frames or forms; the order form is {{{{order_form}}}})", m.as_str().trim()));
    }
    if let Some(m) = EVENT_ATTR.find(html) {
        return Err(format!("event handlers like {} aren't allowed in a theme", m.as_str().trim()));
    }
    if BAD_URL.is_match(html) {
        return Err("links that run code (javascript:) aren't allowed in a theme".into());
    }
    if BAD_CSS.is_match(css) {
        return Err("the CSS can't use @import, expression() or code-running urls; set the font in “Font link” instead".into());
    }
    if !font_url.is_empty() && !font_url.starts_with("https://fonts.googleapis.com/") {
        return Err("the font link must be a https://fonts.googleapis.com/ address".into());
    }

    // The placeholders: balanced, known, and nothing half-written.
    let mut stack: Vec<&str> = Vec::new();
    let mut rest = html.to_string();
    let mut has_form = false;
    for c in TAG.captures_iter(html) {
        let in_each = stack.contains(&"each");
        if let (Some(kind), Some(name)) = (c.get(1), c.get(2)) {
            match kind.as_str() {
                "#each" => {
                    if name.as_str() != "products" {
                        return Err(format!("{{{{#each {}}}}}: you can only loop over products", name.as_str()));
                    }
                    if in_each {
                        return Err("{{#each products}} can't be nested".into());
                    }
                    stack.push("each");
                }
                _ => {
                    let n = name.as_str();
                    if !(known_global(n) || in_each && ITEM_VARS.iter().any(|v| v.0 == n)) || n == "order_form" {
                        return Err(format!("{{{{#if {n}}}}}: there is no placeholder called {n}"));
                    }
                    stack.push("if");
                }
            }
        } else if let Some(t) = c.get(3) {
            match t.as_str() {
                "/if" if stack.last() == Some(&"if") => {
                    stack.pop();
                }
                "/each" if stack.last() == Some(&"each") => {
                    stack.pop();
                }
                "else" if stack.last() == Some(&"if") => {}
                other => return Err(format!("{{{{{other}}}}} doesn't match an opening {{{{#if}}}} or {{{{#each}}}}")),
            }
        } else if let Some(n) = c.get(4) {
            let n = n.as_str();
            let ok = known_global(n) || in_each && ITEM_VARS.iter().any(|v| v.0 == n);
            if !ok {
                return Err(format!("{{{{{n}}}}} isn't a placeholder (see the list on the right){}", if !in_each && ITEM_VARS.iter().any(|v| v.0 == n) { "; bundle values only work inside {{#each products}}" } else { "" }));
            }
            has_form |= n == "order_form";
            if n == "order_form" && in_each {
                return Err("{{order_form}} can't go inside {{#each products}}".into());
            }
        }
        rest = rest.replacen(c.get(0).unwrap().as_str(), "", 1);
    }
    if let Some(open) = stack.last() {
        return Err(format!("a {{{{#{open}}}}} is never closed"));
    }
    if need_form && !has_form {
        return Err("the template needs {{order_form}} where the order form should go".into());
    }
    if !need_form && has_form {
        return Err("the thank-you page can't hold the order form".into());
    }
    if rest.contains("{{") || rest.contains("}}") {
        return Err("a placeholder is malformed: write it as {{name}} with letters, digits and underscores only".into());
    }
    Ok(())
}

#[derive(Serialize)]
pub struct Reference {
    pub variables: Vec<serde_json::Value>,
    pub item: Vec<serde_json::Value>,
}

pub fn reference() -> Reference {
    Reference {
        variables: VARIABLES.iter().map(|v| serde_json::json!({ "name": v.name, "help": v.help, "example": v.example })).collect(),
        item: ITEM_VARS.iter().map(|(n, h)| serde_json::json!({ "name": n, "help": h })).collect(),
    }
}

const P50_HTML: &str = include_str!("../../../themes/prep50/theme.html");
const P50_CSS: &str = include_str!("../../../themes/prep50/theme.css");
const P50_THANKS_HTML: &str = include_str!("../../../themes/prep50/thanks.html");
const P50_THANKS_CSS: &str = include_str!("../../../themes/prep50/thanks.css");
const SALES_HTML: &str = include_str!("../../../themes/prep50-sales/theme.html");
const SALES_CSS: &str = include_str!("../../../themes/prep50-sales/theme.css");

/// What a built-in theme was seeded with, as one short fingerprint.
fn fingerprint(parts: &[&str]) -> String {
    use sha2::{Digest, Sha256};
    let mut h = Sha256::new();
    for p in parts {
        h.update(p.len().to_le_bytes());
        h.update(p.as_bytes());
    }
    hex::encode(h.finalize())[..16].to_string()
}

/// The designs that ship with the server. Added when missing. A built-in nobody has edited is brought up
/// to date when the server ships a newer copy; one that was edited stays as it is.
/// The current Prep50 page is the default the first time it is added.
pub async fn seed_builtin(db: &mut sqlx::PgConnection) -> Result<(), sqlx::Error> {
    let p50 = r##"{"primary":"#0b5d32","primaryText":"#ffffff","accent":"#ffd634","background":"#fffaf0","surface":"#ffffff","text":"#17211b","muted":"#66716b","radius":"22px"}"##;
    let sales = r##"{"primary":"#ef5350","primaryText":"#ffffff","accent":"#e57373","background":"#ffffff","surface":"#ffffff","text":"#444444","muted":"#757575","radius":"6px"}"##;
    let fonts = "https://fonts.googleapis.com/css2?family=Inter:wght@400;600;700;800;900&family=DM+Sans:wght@400;500;600;700&family=Manrope:wght@600;700;800&display=swap";
    struct Seed {
        key: &'static str,
        name: &'static str,
        desc: &'static str,
        tokens: &'static str,
        html: &'static str,
        css: &'static str,
        font: &'static str,
        thanks_html: &'static str,
        thanks_css: &'static str,
    }
    let seeds = [
        Seed { key: "prep50", name: "Prep50 sales page", desc: "The current Prep50 landing page: the story, how topic-by-topic practice works, book covers, sample pages, results, pricing, FAQ and the order form, with its own thank-you page. The default.", tokens: p50, html: P50_HTML, css: P50_CSS, font: fonts, thanks_html: P50_THANKS_HTML, thanks_css: P50_THANKS_CSS },
        Seed { key: "prep50-sales", name: "Prep50 classic", desc: "The older Prep50 sales letter (red, Roboto): banner, the story, a cover for each bundle, pricing and the order form.", tokens: sales, html: SALES_HTML, css: SALES_CSS, font: "https://fonts.googleapis.com/css2?family=Roboto:wght@400;500;700&display=swap", thanks_html: "", thanks_css: "" },
    ];
    for x in seeds {
        let print = fingerprint(&[x.html, x.css, x.font, x.thanks_html, x.thanks_css]);
        let added = sqlx::query(
            "INSERT INTO affiliates.theme (key, name, description, tokens, html, css, font_url, thanks_html, thanks_css, seed_hash, builtin, is_default)
             VALUES ($1, $2, $3, $4::jsonb, $5, $6, $7, $8, $9, $10, true, false)
             ON CONFLICT (key) DO NOTHING",
        )
        .bind(x.key)
        .bind(x.name)
        .bind(x.desc)
        .bind(x.tokens)
        .bind(x.html)
        .bind(x.css)
        .bind(x.font)
        .bind(x.thanks_html)
        .bind(x.thanks_css)
        .bind(&print)
        .execute(&mut *db)
        .await?
        .rows_affected()
            == 1;
        if added && x.key == "prep50" {
            sqlx::query("UPDATE affiliates.theme SET is_default = false WHERE is_default").execute(&mut *db).await?;
            sqlx::query("UPDATE affiliates.theme SET is_default = true WHERE key = 'prep50'").execute(&mut *db).await?;
        }
        if !added {
            let row: Option<(String, String, String, String, String, String)> = sqlx::query_as("SELECT html, css, font_url, thanks_html, thanks_css, seed_hash FROM affiliates.theme WHERE key = $1 AND builtin").bind(x.key).fetch_optional(&mut *db).await?;
            if let Some((h, c, f, th, tc, seeded)) = row {
                let untouched = seeded.is_empty() || seeded == fingerprint(&[&h, &c, &f, &th, &tc]);
                if untouched && seeded != print {
                    sqlx::query("UPDATE affiliates.theme SET html = $2, css = $3, font_url = $4, thanks_html = $5, thanks_css = $6, seed_hash = $7, updated_at = now() WHERE key = $1")
                        .bind(x.key)
                        .bind(x.html)
                        .bind(x.css)
                        .bind(x.font)
                        .bind(x.thanks_html)
                        .bind(x.thanks_css)
                        .bind(&print)
                        .execute(&mut *db)
                        .await?;
                }
            }
        }
    }
    // The older page used to be called “Prep50 sales page”; rename it only if nobody has edited the name.
    sqlx::query("UPDATE affiliates.theme SET name = 'Prep50 classic' WHERE key = 'prep50-sales' AND name = 'Prep50 sales page' AND builtin").execute(&mut *db).await?;
    // Only one theme is described as the default one; the older page's description used to say so too.
    sqlx::query("UPDATE affiliates.theme SET description = 'The older Prep50 sales letter (red, Roboto): banner, the story, a cover for each bundle, pricing and the order form.' WHERE key = 'prep50-sales' AND builtin AND description LIKE '%The default.%'").execute(&mut *db).await?;
    // The “Simple store” starter was dropped. Stores that used it fall back to the default theme.
    sqlx::query("DELETE FROM affiliates.theme WHERE key = 'simple' AND builtin AND NOT is_default").execute(&mut *db).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn built_in_themes_are_valid() {
        validate(P50_HTML, P50_CSS, "https://fonts.googleapis.com/css2?family=Inter").unwrap();
        validate_thanks(P50_THANKS_HTML, P50_THANKS_CSS).unwrap();
        validate(SALES_HTML, SALES_CSS, "https://fonts.googleapis.com/css2?family=Roboto").unwrap();
    }

    #[test]
    fn rejects_what_can_run_code() {
        for bad in ["<script>x</script>", "<p onclick=\"x()\">a</p>", "<a href=\"javascript:alert(1)\">a</a>", "<iframe src=x></iframe>", "<form></form>", "<img src=x onerror=y>"] {
            assert!(validate(bad, "", "").is_err(), "{bad}");
        }
        assert!(validate("<p>hi</p>", "@import url(x);", "").is_err());
        assert!(validate("<p>hi</p>", "", "https://evil.example/font.css").is_err());
    }

    #[test]
    fn checks_placeholders() {
        assert!(validate("<p>{{phone}} {{#if email}}{{email}}{{else}}none{{/if}}</p>{{order_form}}", "", "").is_ok());
        assert!(validate("{{#each products}}{{name}} {{price_text}}{{/each}}{{order_form}}", "", "").is_ok());
        assert!(validate("<p>hi</p>", "", "").is_err(), "no order form");
        assert!(validate("{{price_jamb}} {{name_waec}}{{order_form}}", "", "").is_ok());
        assert!(validate("{{nope}}", "", "").is_err(), "unknown");
        assert!(validate("{{price_text}}", "", "").is_err(), "bundle value outside the loop");
        assert!(validate("{{#if phone}}x", "", "").is_err(), "unclosed");
        assert!(validate("x{{/if}}", "", "").is_err(), "unopened");
        assert!(validate("{{#each things}}{{/each}}", "", "").is_err(), "only products");
        assert!(validate("{{ phone", "", "").is_err(), "malformed");
        assert!(validate("{{#each products}}{{order_form}}{{/each}}", "", "").is_err());
    }
}
