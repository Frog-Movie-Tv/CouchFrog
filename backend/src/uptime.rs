//! What the status page shows: whether the services Frog reads from answer,
//! and whether Oracle Cloud, where Frog runs, reports trouble.
//!
//! A background job (`jobs::check_uptime`) asks each one every few minutes
//! and keeps the last day of answers in memory. `/status.json` only reads
//! that board, so a page refreshed by many people never multiplies the
//! requests Frog sends out. A restart forgets the history; a day of dots is
//! not worth a table.
//!
//! A probe asks for an address that needs no key and reads no data, and one
//! the service does not count against whoever asks (see Metron's). Any
//! answer below 500 counts as up: a 401 from TMDB still proves TMDB is
//! there, and it keeps every key out of these requests and their logs.

use std::collections::VecDeque;
use std::sync::RwLock;
use std::time::{Duration, Instant};

use serde::Serialize;
use serde_json::Value;

/// How often every service is asked again.
pub const EVERY: Duration = Duration::from_secs(60 * 5);

/// One day of checks at `EVERY`.
const KEEP: usize = 288;

/// Slower than this and a service counts as slow, not up.
const SLOW: Duration = Duration::from_secs(3);

/// Longer than this and a service counts as down.
const TIMEOUT: Duration = Duration::from_secs(10);

/// Oracle's public status feed. It needs no key and allows any origin.
const OCI_STATUS: &str = "https://ocistatus.oraclecloud.com/api/v2/status.json";

/// The services Frog reads from, with an address on each that needs no key.
/// One that wants a key answers this address with 400 or 401, which still
/// says it is there (`judge`): only no answer, or a 5xx, is down.
pub const PROBES: [(&str, &str); 10] = [
    ("TMDB", "https://api.themoviedb.org/3/configuration"),
    ("AniList", "https://graphql.anilist.co"),
    ("TVmaze", "https://api.tvmaze.com/shows/1"),
    (
        "Open Library",
        "https://openlibrary.org/search.json?q=frog&limit=1",
    ),
    (
        "Wikidata",
        "https://www.wikidata.org/w/api.php?action=query&meta=siteinfo&format=json",
    ),
    // Which chapters a manga's volumes hold.
    (
        "Wikipedia",
        "https://en.wikipedia.org/w/api.php?action=query&meta=siteinfo&format=json",
    ),
    // Books' first source, when the instance has its key.
    ("Hardcover", "https://api.hardcover.app/v1/graphql"),
    // Scores from other sites.
    ("MDBList", "https://api.mdblist.com/"),
    // Comics, when the instance has its key. Never its API: without the key
    // that answers 401, and Metron's firewall shuts an address out for a day
    // after three of those in five minutes, which a restart was enough for.
    ("Metron", "https://metron.cloud/robots.txt"),
    // Sign-up's check that a person is signing up.
    (
        "Cloudflare Turnstile",
        "https://challenges.cloudflare.com/turnstile/v0/siteverify",
    ),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum State {
    Up,
    Slow,
    Down,
}

/// One answer from one service.
#[derive(Clone, Debug, Serialize)]
pub struct Check {
    pub at: String,
    pub state: State,
    /// Milliseconds until the answer, or `None` when none came.
    pub ms: Option<u64>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Service {
    pub name: String,
    pub history: VecDeque<Check>,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Oracle {
    /// Oracle's own words, such as "Normal Performance".
    pub description: Option<String>,
    /// Oracle's level: none, minor, major or critical.
    pub indicator: Option<String>,
    pub checked: Option<String>,
}

/// Everything the job has learned, shared with the route.
#[derive(Default)]
pub struct Board {
    services: RwLock<Vec<Service>>,
    oracle: RwLock<Oracle>,
}

impl Board {
    pub fn record(&self, name: &str, check: Check) {
        // A poisoned lock means a panic mid-write; the history is only a
        // picture, so carry on with what is there.
        let mut services = self.services.write().unwrap_or_else(|e| e.into_inner());
        let index = match services.iter().position(|s| s.name == name) {
            Some(i) => i,
            None => {
                services.push(Service {
                    name: name.to_string(),
                    history: VecDeque::new(),
                });
                services.len() - 1
            }
        };
        let history = &mut services[index].history;
        history.push_back(check);
        while history.len() > KEEP {
            history.pop_front();
        }
    }

    pub fn set_oracle(&self, oracle: Oracle) {
        *self.oracle.write().unwrap_or_else(|e| e.into_inner()) = oracle;
    }

    pub fn services(&self) -> Vec<Service> {
        self.services
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    pub fn oracle(&self) -> Oracle {
        self.oracle
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }
}

/// What an answer means. Kept apart from the request so it can be tested.
pub fn judge(status: Option<u16>, took: Duration) -> State {
    match status {
        Some(code) if code < 500 && took <= SLOW => State::Up,
        Some(code) if code < 500 => State::Slow,
        _ => State::Down,
    }
}

/// Ask one service once.
pub async fn probe(http: &reqwest::Client, url: &str) -> Check {
    let started = Instant::now();
    let answer = http.get(url).timeout(TIMEOUT).send().await;
    let took = started.elapsed();
    let status = answer.ok().map(|r| r.status().as_u16());
    Check {
        at: crate::clock::now(),
        state: judge(status, took),
        ms: status.map(|_| took.as_millis() as u64),
    }
}

/// Read Oracle's feed. On any failure, say nothing rather than guess.
pub async fn oracle(http: &reqwest::Client) -> Oracle {
    let body: Option<Value> = match http.get(OCI_STATUS).timeout(TIMEOUT).send().await {
        Ok(r) if r.status().is_success() => r.json().await.ok(),
        _ => None,
    };
    read_oracle(body.as_ref())
}

pub fn read_oracle(body: Option<&Value>) -> Oracle {
    let status = body.and_then(|b| b.get("status"));
    let text = |key: &str| {
        status
            .and_then(|s| s.get(key))
            .and_then(Value::as_str)
            .map(str::to_string)
    };
    Oracle {
        description: text("description"),
        indicator: text("indicator"),
        checked: Some(crate::clock::now()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// A keyless call to Metron's API is a failed sign-in there, and a few
    /// of them shut this server out for a day.
    #[test]
    fn metron_is_never_asked_through_its_api() {
        let (_, url) = PROBES.iter().find(|(name, _)| *name == "Metron").unwrap();
        assert!(!url.contains("/api"), "{url}");
    }

    #[test]
    fn an_answer_below_500_is_up() {
        assert_eq!(judge(Some(200), Duration::from_millis(80)), State::Up);
        // TMDB without a key still answered.
        assert_eq!(judge(Some(401), Duration::from_millis(80)), State::Up);
    }

    #[test]
    fn a_slow_answer_is_slow_and_none_is_down() {
        assert_eq!(judge(Some(200), Duration::from_secs(5)), State::Slow);
        assert_eq!(judge(Some(503), Duration::from_millis(80)), State::Down);
        assert_eq!(judge(None, Duration::from_millis(80)), State::Down);
    }

    #[test]
    fn the_board_keeps_one_day() {
        let board = Board::default();
        for _ in 0..KEEP + 10 {
            board.record(
                "TVmaze",
                Check {
                    at: "2026-12-08T12:00:00Z".into(),
                    state: State::Up,
                    ms: Some(50),
                },
            );
        }
        let services = board.services();
        assert_eq!(services.len(), 1);
        assert_eq!(services[0].history.len(), KEEP);
    }

    #[test]
    fn oracle_is_read_or_left_empty() {
        let body = json!({"status": {"description": "Normal Performance", "indicator": "none"}});
        let read = read_oracle(Some(&body));
        assert_eq!(read.description.as_deref(), Some("Normal Performance"));
        assert_eq!(read.indicator.as_deref(), Some("none"));

        let empty = read_oracle(None);
        assert!(empty.description.is_none() && empty.indicator.is_none());
    }
}
