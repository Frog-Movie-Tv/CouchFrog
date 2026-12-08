//! The brand and the instance's addresses.
//!
//! Names come from `brand.json` at the root of the repository, compiled in by
//! `build.rs`, so a rename is one line there and reaches the frontend too.
//! Use `env!("BRAND_NAME")` where a literal is needed (`concat!`).
//!
//! Addresses are never written in the code. They are the instance's own,
//! read from its environment once: `APP_URL`, and `API_URL`, `STATUS_URL`
//! and `CALENDAR_URL` for the parts that live on other hosts. Any of them may
//! be empty, and whatever points at an empty one stays hidden.

use std::sync::OnceLock;

use serde::Serialize;

pub const NAME: &str = env!("BRAND_NAME");
/// Lower case and plain, for file names and identifiers.
pub const SLUG: &str = env!("BRAND_SLUG");
pub const ORGANISATION: &str = env!("BRAND_ORGANISATION");
pub const TAGLINE: &str = env!("BRAND_TAGLINE");
pub const DESCRIPTION: &str = env!("BRAND_DESCRIPTION");
pub const REPOSITORY: &str = env!("BRAND_REPOSITORY");

/// The User-Agent every outgoing request carries.
pub const USER_AGENT: &str = concat!(env!("BRAND_NAME"), "/", env!("CARGO_PKG_VERSION"));

#[derive(Clone, Debug, Default, Serialize, PartialEq, Eq)]
pub struct Links {
    /// Where the app itself is served, for canonical addresses and links
    /// that leave it. Empty means the address the browser is on.
    pub app: Option<String>,
    pub api: Option<String>,
    pub status: Option<String>,
    pub calendar: Option<String>,
}

impl Links {
    pub fn from_lookup(get: impl Fn(&str) -> Option<String>) -> Self {
        let read = |key: &str| {
            get(key)
                .map(|v| v.trim().trim_end_matches('/').to_string())
                .filter(|v| v.starts_with("https://") || v.starts_with("http://"))
        };
        Self {
            app: read("APP_URL"),
            api: read("API_URL"),
            status: read("STATUS_URL"),
            calendar: read("CALENDAR_URL"),
        }
    }
}

/// The instance's addresses, read from the environment the first time.
pub fn links() -> &'static Links {
    static LINKS: OnceLock<Links> = OnceLock::new();
    LINKS.get_or_init(|| Links::from_lookup(|key| std::env::var(key).ok()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_empty_or_odd_address_is_no_address() {
        let links = Links::from_lookup(|key| match key {
            "APP_URL" => Some(" https://example.test/ ".into()),
            "API_URL" => Some(String::new()),
            "STATUS_URL" => Some("status.example.test".into()),
            _ => None,
        });
        assert_eq!(links.app.as_deref(), Some("https://example.test"));
        assert_eq!(links.api, None);
        assert_eq!(links.status, None);
        assert_eq!(links.calendar, None);
    }

    #[test]
    fn the_name_comes_from_brand_json() {
        assert!(!NAME.is_empty());
        assert!(USER_AGENT.starts_with(NAME));
        assert_eq!(SLUG, SLUG.to_lowercase());
    }
}
