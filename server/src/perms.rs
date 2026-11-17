//! Roles and permissions. A permission is `area.read`, `area.write`, `area.*`
//! or `*`; write implies read. Office users have one role; agents and
//! affiliates are not roles but separate kinds of sign-in with their own scoped
//! routes (see `auth`).

use std::collections::HashSet;

pub struct Area {
    pub key: &'static str,
    pub label: &'static str,
    pub description: &'static str,
}

pub const AREAS: &[Area] = &[
    Area { key: "dashboard", label: "Overview", description: "The overview and its figures." },
    Area { key: "orders", label: "Orders", description: "Confirming orders, handing them to agents, delivery and archiving." },
    Area { key: "agents", label: "Agents", description: "Agents, their logins and their reports." },
    Area { key: "stock", label: "Stock", description: "Issuing books to agents, the ledger, counts and variances." },
    Area { key: "payments", label: "Payments", description: "Money agents turn in: who owes what, payments received, and marking orders paid." },
    Area { key: "affiliates", label: "Affiliates", description: "Affiliates, their earnings and their logins." },
    Area { key: "storefronts", label: "Storefronts", description: "Affiliate pages: prices, themes, domains and publishing." },
    Area { key: "exports", label: "Exports", description: "Downloading records as CSV." },
    Area { key: "settings", label: "Settings", description: "Book cost, office cut, order sources and WhatsApp." },
    Area { key: "audit", label: "Activity log", description: "Who changed what." },
    Area { key: "team", label: "Team", description: "Office users and roles. Resetting a password is owner-only." },
];

fn is_area(a: &str) -> bool {
    AREAS.iter().any(|x| x.key == a)
}

/// Whether `perms` grant `area` for reading, or for writing when `write`.
pub fn allows(perms: &[String], area: &str, write: bool) -> bool {
    perms.iter().any(|p| {
        p == "*"
            || *p == format!("{area}.*")
            || *p == format!("{area}.write")
            || (!write && *p == format!("{area}.read"))
    })
}

pub fn is_owner(perms: &[String]) -> bool {
    perms.iter().any(|p| p == "*")
}

/// Every permission that can be granted, `*` first.
pub fn catalogue() -> Vec<String> {
    let mut out = vec!["*".to_string()];
    for a in AREAS {
        out.push(format!("{}.read", a.key));
        out.push(format!("{}.write", a.key));
    }
    out
}

/// Checks a role's permission list and returns it sorted without duplicates.
pub fn normalise(perms: Vec<String>) -> Result<Vec<String>, String> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for p in perms {
        let p = p.trim().to_string();
        let ok = p == "*"
            || p.split_once('.').map(|(area, action)| is_area(area) && matches!(action, "read" | "write" | "*")).unwrap_or(false);
        if !ok {
            return Err(format!("unknown permission {p:?}"));
        }
        if seen.insert(p.clone()) {
            out.push(p);
        }
    }
    out.sort();
    Ok(out)
}

/// The area and access a request to `/api/<path>` needs. `None` means the path
/// isn't covered by an area: only an owner may use it.
pub fn area_of(method: &str, path: &str) -> Option<(&'static str, bool)> {
    let write = !matches!(method, "GET" | "HEAD" | "OPTIONS");
    let rest = path.trim_start_matches('/').strip_prefix("api/").unwrap_or(path.trim_start_matches('/'));
    let first = rest.split('/').next().unwrap_or("");
    let area = match first {
        "overview" => "dashboard",
        "orders" | "subjects" => "orders",
        "agents" => "agents",
        "stock" => "stock",
        "payments" => "payments",
        "affiliates" => "affiliates",
        "storefront" => "storefronts",
        "exports" => return Some(("exports", false)),
        "settings" | "sources" => "settings",
        "audit" => "audit",
        "team" | "roles" => "team",
        _ => return None,
    };
    Some((area, write))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn grants() {
        assert!(allows(&p(&["*"]), "team", true));
        assert!(allows(&p(&["orders.*"]), "orders", true));
        assert!(allows(&p(&["orders.write"]), "orders", false), "write implies read");
        assert!(allows(&p(&["orders.read"]), "orders", false));
        assert!(!allows(&p(&["orders.read"]), "orders", true));
        assert!(!allows(&p(&["orders.*"]), "agents", false));
        assert!(!allows(&p(&[]), "orders", false));
    }

    #[test]
    fn normalising() {
        assert_eq!(normalise(p(&["orders.read", "orders.read", "agents.*"])).unwrap(), p(&["agents.*", "orders.read"]));
        assert!(normalise(p(&["nope.read"])).is_err());
        assert!(normalise(p(&["orders.delete"])).is_err());
        assert!(normalise(p(&["orders"])).is_err());
        assert_eq!(normalise(p(&["*"])).unwrap(), p(&["*"]));
    }

    #[test]
    fn paths() {
        assert_eq!(area_of("GET", "/api/orders"), Some(("orders", false)));
        assert_eq!(area_of("PATCH", "/api/orders/abc"), Some(("orders", true)));
        assert_eq!(area_of("POST", "/api/stock/entries"), Some(("stock", true)));
        assert_eq!(area_of("POST", "/api/payments/mark"), Some(("payments", true)));
        assert_eq!(area_of("GET", "/api/payments/summary"), Some(("payments", false)));
        assert_eq!(area_of("GET", "/api/storefront/products"), Some(("storefronts", false)));
        assert_eq!(area_of("GET", "/api/exports/orders.csv"), Some(("exports", false)));
        assert_eq!(area_of("PUT", "/api/team/users/1"), Some(("team", true)));
        assert_eq!(area_of("GET", "/api/unknown"), None);
    }

    #[test]
    fn every_area_has_a_route() {
        // A new area needs a route prefix in `area_of`; this catches forgetting.
        for a in AREAS {
            let prefix = match a.key {
                "dashboard" => "overview",
                "storefronts" => "storefront",
                other => other,
            };
            assert_eq!(area_of("GET", &format!("/api/{prefix}")).map(|x| x.0), Some(a.key), "{}", a.key);
        }
    }
}
