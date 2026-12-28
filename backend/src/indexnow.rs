//! IndexNow: telling search engines (Bing, Yandex, Naver, Seznam and the
//! others that share it) which public pages are new or changed, so they
//! come and read them instead of waiting for the sitemap.
//!
//! It runs only in production: with `INDEXNOW_KEY` set (on production's
//! `.env` alone) and an `APP_URL` that is a real public https address, not
//! localhost, an IP or a staging host. The key is published on purpose: the
//! engines read it back from `/{key}.txt` to see the site asked.
//!
//! Nothing a request does waits on it. A title that is stored for the first
//! time, or whose name, synopsis, date or pictures change, is noted
//! (`title_changed`, a set insert), and the worker sends what has gathered
//! every few minutes in one request (`flush`), so an import of six hundred
//! titles is one ping. Only what the sitemap lists goes: a title the
//! quality gate has not passed, search and every private page never do.
//! `frog indexnow-seed` sends the whole sitemap once.

use std::collections::BTreeSet;
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use serde_json::json;

use crate::state::AppState;
use crate::timing::Timed;

/// The shared endpoint; every engine that takes part hears of it.
const ENDPOINT: &str = "https://api.indexnow.org/indexnow";

/// The most URLs IndexNow takes in one request.
pub const BATCH: usize = 10_000;

/// How long what has changed gathers before it is sent.
pub const EVERY: Duration = Duration::from_secs(5 * 60);

/// Where and as whom to ping.
#[derive(Debug, Clone, PartialEq)]
pub struct Setup {
    pub key: String,
    /// The site's host, as IndexNow names it ("example.com").
    pub host: String,
    /// The site's address without a trailing slash ("https://example.com").
    pub app: String,
    endpoint: String,
}

impl Setup {
    /// The key file's path: `/{key}.txt`.
    pub fn key_path(&self) -> String {
        format!("/{}.txt", self.key)
    }

    pub fn key_location(&self) -> String {
        format!("{}{}", self.app, self.key_path())
    }
}

/// The setup from the environment, read once; `None` anywhere but production.
pub fn setup() -> Option<&'static Setup> {
    static SETUP: OnceLock<Option<Setup>> = OnceLock::new();
    SETUP
        .get_or_init(|| {
            // A copy that only answers this computer is not the live site,
            // whatever its settings say: its title numbers are its own.
            if only_here(std::env::var("FROG_BIND").ok().as_deref()) {
                return None;
            }
            read(
                std::env::var("INDEXNOW_KEY").ok().as_deref(),
                crate::brand::links().app.as_deref(),
                std::env::var("INDEXNOW_URL").ok().as_deref(),
            )
        })
        .as_ref()
}

/// Whether the server answers its own computer alone.
fn only_here(bind: Option<&str>) -> bool {
    bind.and_then(|b| b.trim().parse::<std::net::SocketAddr>().ok())
        .is_some_and(|b| b.ip().is_loopback())
}

/// The setup from a key and the site's address: only a key IndexNow
/// accepts (8 to 128 letters, digits or dashes) and a public https host.
pub fn read(key: Option<&str>, app: Option<&str>, endpoint: Option<&str>) -> Option<Setup> {
    let key = key?.trim();
    let fits = (8..=128).contains(&key.len())
        && key.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-');
    if !fits {
        return None;
    }
    let app = app?.trim().trim_end_matches('/');
    let host = app.strip_prefix("https://")?;
    let bare = host.split(':').next().unwrap_or(host);
    let local = bare == "localhost"
        || bare.ends_with(".localhost")
        || bare.ends_with(".test")
        || bare.parse::<std::net::IpAddr>().is_ok()
        || bare.starts_with('[');
    if bare.is_empty() || host.contains('/') || local || is_staging(bare) {
        return None;
    }
    Some(Setup {
        key: key.to_string(),
        host: host.to_string(),
        app: app.to_string(),
        endpoint: endpoint
            .map(str::trim)
            .filter(|e| !e.is_empty())
            .unwrap_or(ENDPOINT)
            .to_string(),
    })
}

/// A host whose name says it is not the live site.
fn is_staging(host: &str) -> bool {
    host.split(['.', '-']).any(|part| {
        matches!(
            part,
            "staging" | "stage" | "dev" | "test" | "preview" | "qa"
        )
    })
}

#[derive(Default)]
struct Pending {
    titles: BTreeSet<i64>,
    paths: BTreeSet<String>,
}

fn pending() -> &'static Mutex<Pending> {
    static PENDING: OnceLock<Mutex<Pending>> = OnceLock::new();
    PENDING.get_or_init(Mutex::default)
}

/// A title was stored or its page's words or pictures changed. Free when
/// IndexNow is off; never waits on anything.
pub fn title_changed(title_id: i64) {
    if setup().is_none() {
        return;
    }
    if let Ok(mut p) = pending().lock() {
        p.titles.insert(title_id);
    }
}

/// An open page with words of its own changed (a release that rewrote it).
/// Anything the sitemap does not list is ignored.
pub fn page_changed(path: &str) {
    if setup().is_none() || !crate::seo::listed_page(path) {
        return;
    }
    if let Ok(mut p) = pending().lock() {
        p.paths.insert(path.to_string());
    }
}

/// The worker's turn: send what has gathered since the last one.
pub async fn flush(state: &AppState) -> Option<Duration> {
    let Some(setup) = setup() else {
        // Off for good on this instance: the setup is read once.
        return None;
    };
    let taken = match pending().lock() {
        Ok(mut p) => std::mem::take(&mut *p),
        Err(_) => return Some(EVERY),
    };
    if taken.titles.is_empty() && taken.paths.is_empty() {
        return Some(EVERY);
    }
    let mut urls: Vec<String> = taken
        .paths
        .iter()
        .map(|p| format!("{}{}", setup.app, if p == "/" { "" } else { p }))
        .collect();
    let ids: Vec<i64> = taken.titles.into_iter().collect();
    // Shared: titles are nobody's. Only what the sitemap lists
    // (`seo::listed`): not merged away, and passed by the quality gate.
    let indexed: Result<Vec<(i64,)>, _> = sqlx::query_as(
        "SELECT id FROM title
          WHERE id IN (SELECT value FROM json_each(?))
            AND merged_into IS NULL
            AND quality_tier = 'listable'",
    )
    .bind(json!(ids).to_string())
    .fetch_all(&state.pool)
    .await;
    match indexed {
        Ok(rows) => urls.extend(
            rows.into_iter()
                .map(|(id,)| format!("{}/t/{id}", setup.app)),
        ),
        Err(e) => tracing::warn!(error = %e, "IndexNow: changed titles could not be read"),
    }
    if let Err(e) = submit(&state.http, setup, &urls).await {
        tracing::warn!(error = %e, urls = urls.len(), "IndexNow ping failed");
    }
    Some(EVERY)
}

/// Sends `urls` in requests of at most `BATCH`; how many were accepted.
/// An engine answers 200 or 202 when it takes them.
pub async fn submit(
    http: &reqwest::Client,
    setup: &Setup,
    urls: &[String],
) -> anyhow::Result<usize> {
    let mut sent = 0;
    for batch in urls.chunks(BATCH) {
        let res = http
            .post(&setup.endpoint)
            .timeout(Duration::from_secs(30))
            .json(&body(setup, batch))
            .timed("indexnow")
            .await?;
        let status = res.status();
        if !status.is_success() {
            let said = res.text().await.unwrap_or_default();
            anyhow::bail!(
                "IndexNow answered {status} after {sent} URLs: {}",
                said.chars().take(200).collect::<String>()
            );
        }
        sent += batch.len();
        tracing::info!(urls = batch.len(), "IndexNow pinged");
    }
    Ok(sent)
}

fn body(setup: &Setup, urls: &[String]) -> serde_json::Value {
    json!({
        "host": setup.host,
        "key": setup.key,
        "keyLocation": setup.key_location(),
        "urlList": urls,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: &str = "0123456789abcdef0123456789abcdef";

    #[test]
    fn only_a_public_https_site_with_a_good_key_pings() {
        let s = read(Some(KEY), Some("https://example.com/"), None).unwrap();
        assert_eq!(s.host, "example.com");
        assert_eq!(s.app, "https://example.com");
        assert_eq!(s.key_location(), format!("https://example.com/{KEY}.txt"));
        assert_eq!(s.endpoint, ENDPOINT);

        for app in [
            "http://example.com",
            "https://localhost:8080",
            "https://127.0.0.1",
            "https://[::1]",
            "https://frog.test",
            "https://staging.example.com",
            "https://example-dev.example.com",
            "https://example.com/app",
            "https://",
        ] {
            assert_eq!(read(Some(KEY), Some(app), None), None, "{app}");
        }
        assert_eq!(read(None, Some("https://example.com"), None), None);
        // A development copy with the live site's settings pings nobody.
        assert!(only_here(Some("127.0.0.1:8080")));
        assert!(!only_here(Some("0.0.0.0:8080")) && !only_here(None));
        assert_eq!(read(Some(KEY), None, None), None);
        for key in ["short", "has space in it here", "../../etc/passwd", ""] {
            assert_eq!(
                read(Some(key), Some("https://example.com"), None),
                None,
                "{key}"
            );
        }
    }

    #[test]
    fn a_ping_says_who_it_is_and_where_its_key_lies() {
        let s = read(
            Some(KEY),
            Some("https://example.com"),
            Some("http://127.0.0.1:1/x"),
        )
        .unwrap();
        let b = body(&s, &["https://example.com/t/1".to_string()]);
        assert_eq!(b["host"], "example.com");
        assert_eq!(b["key"], KEY);
        assert_eq!(b["keyLocation"], format!("https://example.com/{KEY}.txt"));
        assert_eq!(b["urlList"][0], "https://example.com/t/1");
        assert_eq!(s.endpoint, "http://127.0.0.1:1/x");
    }
}
