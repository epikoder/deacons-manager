//! Rules that need no database: states and regions, hosts, prices and what an
//! affiliate earns. Kept apart so they can be tested on their own.

use regex::Regex;
use std::sync::LazyLock;

use crate::util::normalize_phone;

/// The 36 states and the FCT, as the order forms list them.
pub const STATES: [&str; 37] = [
    "Abia", "Adamawa", "Akwa Ibom", "Anambra", "Bauchi", "Bayelsa", "Benue", "Borno", "Cross River", "Delta", "Ebonyi", "Edo", "Ekiti", "Enugu", "FCT", "Gombe", "Imo", "Jigawa", "Kaduna", "Kano",
    "Katsina", "Kebbi", "Kogi", "Kwara", "Lagos", "Nasarawa", "Niger", "Ogun", "Ondo", "Osun", "Oyo", "Plateau", "Rivers", "Sokoto", "Taraba", "Yobe", "Zamfara",
];

/// The books an agent can hold (the names the order forms use).
pub const SUBJECTS: [&str; 25] = [
    "Further Mathematics", "Mathematics SSCE", "Mathematics UTME", "English SSCE", "English UTME", "Literature SSCE", "Literature UTME", "Physics SSCE", "Physics UTME", "Chemistry SSCE",
    "Chemistry UTME", "Biology SSCE", "Biology UTME", "Agriculture", "Geography", "Commerce SSCE", "Commerce UTME", "Economics SSCE", "Economics UTME", "Government SSCE", "Government UTME", "CRS SSCE",
    "CRS UTME", "Civic Education and Trade subjects", "Financial Accounting",
];

pub fn region_of(state: &str) -> &'static str {
    match state {
        "Benue" | "FCT" | "Kogi" | "Kwara" | "Nasarawa" | "Niger" | "Plateau" => "North Central",
        "Adamawa" | "Bauchi" | "Borno" | "Gombe" | "Taraba" | "Yobe" => "North East",
        "Jigawa" | "Kaduna" | "Kano" | "Katsina" | "Kebbi" | "Sokoto" | "Zamfara" => "North West",
        "Abia" | "Anambra" | "Ebonyi" | "Enugu" | "Imo" => "South East",
        "Akwa Ibom" | "Bayelsa" | "Cross River" | "Delta" | "Edo" | "Rivers" => "South South",
        "Ekiti" | "Lagos" | "Ogun" | "Ondo" | "Osun" | "Oyo" => "South West",
        _ => "Other",
    }
}

/// Matches a typed state to the list, ignoring case and a trailing " State".
pub fn canonical_state(input: &str) -> Option<&'static str> {
    let mut s = input.trim().to_lowercase();
    if let Some(x) = s.strip_suffix(" state") {
        s = x.to_string();
    }
    if matches!(s.as_str(), "abuja" | "fct abuja" | "f.c.t" | "federal capital territory" | "federal capital territory abuja") {
        s = "fct".into();
    }
    STATES.iter().copied().find(|st| st.to_lowercase() == s)
}

static HOST: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^([a-z0-9]([a-z0-9-]{0,61}[a-z0-9])?\.)+[a-z]{2,24}$").unwrap());

/// "https://www.Nanyalove.com.ng/path" -> "nanyalove.com.ng".
pub fn normalize_host(input: &str) -> Option<String> {
    let mut h = input.trim().to_lowercase();
    for p in ["https://", "http://"] {
        if let Some(x) = h.strip_prefix(p) {
            h = x.to_string();
        }
    }
    if let Some(i) = h.find(['/', '?', '#']) {
        h.truncate(i);
    }
    if let Some(i) = h.find(':') {
        h.truncate(i);
    }
    if let Some(x) = h.strip_prefix("www.") {
        h = x.to_string();
    }
    HOST.is_match(&h).then_some(h)
}

/// The international form wa.me wants: 2348031234567 ("" when not a phone).
pub fn whatsapp_number(local: &str) -> String {
    normalize_phone(local).map(|p| format!("234{}", &p[1..])).unwrap_or_default()
}

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub struct Sale {
    pub base: i64,
    pub markup: i64,
    pub amount: i64,
}

/// Prices a product for an affiliate. A markup is never negative and never
/// above `max_markup` (0 means no limit).
pub fn quote(base: i64, markup: i64, max_markup: i64) -> Sale {
    let mut m = markup.max(0);
    if max_markup > 0 && m > max_markup {
        m = max_markup;
    }
    Sale { base, markup: m, amount: base + m }
}

/// The office's cut of an order: a percentage of the default price only (the
/// markup is entirely the affiliate's), rounded to the nearest naira.
pub fn office_charge(base: i64, rate_pct: i64) -> i64 {
    (base * rate_pct + 50) / 100
}

/// What an affiliate makes on a delivered order: what the customer paid, less
/// the books, the office's cut and the delivery, never below zero.
pub fn earning(amount: i64, book_cost: i64, office_charge: i64, delivery_cost: i64) -> i64 {
    (amount - book_cost - office_charge - delivery_cost).max(0)
}

/// What an agent turns in for a delivered order: what the customer paid, less the delivery pay the agent keeps out of
/// the cash. Never below zero. (An order whose delivery pay hasn't been set yet counts it as nothing.)
pub fn amount_due(order_amount: i64, delivery_cost: i64) -> i64 {
    (order_amount - delivery_cost.max(0)).max(0)
}

/// The smallest payment taken online: Paystack won't charge less, and a handful of naira isn't worth a charge.
pub const MIN_ONLINE_PAYMENT: i64 = 100;

/// Unit costs of books for the order's `books` (subject -> count).
pub fn book_total(books: &serde_json::Value, unit_cost: i64) -> i64 {
    books.as_object().map(|m| m.values().filter_map(|v| v.as_i64()).sum::<i64>() * unit_cost).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quoting() {
        assert_eq!(quote(15000, 0, 20000), Sale { base: 15000, markup: 0, amount: 15000 });
        assert_eq!(quote(15000, 2500, 20000).amount, 17500);
        assert_eq!(quote(15000, -500, 20000).markup, 0);
        assert_eq!(quote(15000, 50000, 20000).markup, 20000);
        assert_eq!(quote(15000, 50000, 0).amount, 65000);
    }

    #[test]
    fn earnings() {
        // JAMB bundle: 15,000, 4 books at 1,200, office 10%.
        let office = office_charge(15000, 10);
        assert_eq!(office, 1500);
        assert_eq!(earning(15000, 4800, office, 2000), 6700);
        assert_eq!(earning(17500, 4800, office, 2000), 9200, "a markup is all the affiliate's");
        assert_eq!(earning(5000, 4800, office, 9000), 0);
    }

    #[test]
    fn amounts_due() {
        assert_eq!(amount_due(15000, 2000), 13000);
        assert_eq!(amount_due(15000, 0), 15000, "no delivery pay set: nothing is kept");
        assert_eq!(amount_due(1500, 2000), 0, "never negative");
        assert_eq!(amount_due(15000, -50), 15000, "a negative pay is not extra money");
    }

    #[test]
    fn states() {
        assert_eq!(canonical_state("lagos state"), Some("Lagos"));
        assert_eq!(canonical_state(" abuja "), Some("FCT"));
        assert_eq!(canonical_state("Federal Capital Territory"), Some("FCT"));
        assert_eq!(canonical_state("AKWA IBOM"), Some("Akwa Ibom"));
        assert_eq!(canonical_state("Atlantis"), None);
        for s in STATES {
            assert_ne!(region_of(s), "Other", "{s}");
        }
    }

    #[test]
    fn hosts() {
        assert_eq!(normalize_host("https://www.Nanyalove.com.ng/path?x=1").as_deref(), Some("nanyalove.com.ng"));
        assert_eq!(normalize_host("HTTP://Example.COM:8080").as_deref(), Some("example.com"));
        for bad in ["", "localhost", "not a host", "-bad.com", "a..com"] {
            assert_eq!(normalize_host(bad), None, "{bad}");
        }
        assert_eq!(whatsapp_number("0803 123 4567"), "2348031234567");
        assert_eq!(whatsapp_number("nope"), "");
    }

    #[test]
    fn books() {
        assert_eq!(book_total(&serde_json::json!({"English SSCE": 2, "Mathematics SSCE": 2}), 1200), 4800);
        assert_eq!(book_total(&serde_json::json!({}), 1200), 0);
    }
}
