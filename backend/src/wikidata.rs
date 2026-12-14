//! Wikidata: which film or show was made from which book or manga.
//!
//! Wikidata says a film is "based on" (P144) a work, and gives the film its
//! TMDB id (P4947 for films, P4983 for shows) and the work its Open Library
//! id (P648) or AniList manga id (P8731). That is all that is read here: a
//! pair of ids, never a name or picture, which come from TMDB, Open Library
//! and AniList as everywhere else.
//!
//! The query service is public and keyless. It asks for a descriptive
//! User-Agent and allows each caller about a minute of query time a minute,
//! so queries go one at a time, a second apart, and each title is asked
//! about once a month at most (`adaptations`).

use crate::timing::Timed;
use std::time::{Duration, Instant};

use reqwest::header::{ACCEPT, USER_AGENT};
use serde_json::Value;

use crate::error::{AppError, AppResult};
use crate::state::AppState;

const SPACING: Duration = Duration::from_millis(1_000);

static GATE: tokio::sync::Mutex<Option<Instant>> = tokio::sync::Mutex::const_new(None);

/// What a film or show was made from, as Wikidata names it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source {
    /// An Open Library work (`OL…W`) or edition (`OL…M`), as written there.
    OpenLibrary(String),
    AniListManga(i64),
}

/// A film or show by its TMDB id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Screen {
    pub kind: &'static str,
    pub tmdb_id: i64,
}

async fn turn() {
    let mut last = GATE.lock().await;
    if let Some(at) = *last {
        let since = at.elapsed();
        if since < SPACING {
            tokio::time::sleep(SPACING - since).await;
        }
    }
    *last = Some(Instant::now());
}

/// One query's rows, each a map from variable to value.
pub(crate) async fn select(state: &AppState, query: &str) -> AppResult<Vec<Value>> {
    turn().await;
    let res = state
        .http
        .get(&state.config.books.wikidata_url)
        .query(&[("query", query)])
        .header(USER_AGENT, crate::openlibrary::user_agent(state))
        .header(ACCEPT, "application/sparql-results+json")
        .timeout(Duration::from_secs(20))
        .timed("wikidata")
        .await
        .map_err(|e| AppError::Books(format!("Wikidata: {}", e.without_url())))?;
    let status = res.status();
    if !status.is_success() {
        return Err(AppError::Books(format!("Wikidata answered {status}")));
    }
    let body: Value = res
        .json()
        .await
        .map_err(|e| AppError::Books(format!("Wikidata: {}", e.without_url())))?;
    Ok(body["results"]["bindings"]
        .as_array()
        .cloned()
        .unwrap_or_default())
}

pub(crate) fn value<'a>(row: &'a Value, name: &str) -> Option<&'a str> {
    row[name]["value"].as_str()
}

/// Text as a SPARQL string literal.
fn literal(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' | '\r' => out.push(' '),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// The query for what a film or show was made from.
pub fn sources_query(screen: &Screen) -> String {
    let property = if screen.kind == "movie" {
        "P4947"
    } else {
        "P4983"
    };
    format!(
        "SELECT ?ol ?manga WHERE {{
           ?screen wdt:{property} \"{id}\" ; wdt:P144 ?work .
           OPTIONAL {{ ?work wdt:P648 ?ol }}
           OPTIONAL {{ ?work wdt:P8731 ?manga }}
         }} LIMIT 40",
        id = screen.tmdb_id
    )
}

/// What a film or show was made from: books by their Open Library ids, manga
/// by their AniList ids.
pub async fn sources_of(state: &AppState, screen: &Screen) -> AppResult<Vec<Source>> {
    let rows = select(state, &sources_query(screen)).await?;
    Ok(read_sources(&rows))
}

/// `sources_of`'s rows, each source once.
pub fn read_sources(rows: &[Value]) -> Vec<Source> {
    let mut out: Vec<Source> = Vec::new();
    for row in rows {
        let found = [
            value(row, "ol")
                .filter(|k| k.starts_with("OL") && (k.ends_with('W') || k.ends_with('M')))
                .map(|k| Source::OpenLibrary(k.to_string())),
            value(row, "manga")
                .and_then(|m| m.parse().ok())
                .filter(|m: &i64| *m > 0)
                .map(Source::AniListManga),
        ];
        for s in found.into_iter().flatten() {
            if !out.contains(&s) {
                out.push(s);
            }
        }
    }
    out
}

/// A book or manga as Wikidata may know it.
pub struct Work<'a> {
    /// Open Library keys it is known by (`OL82563W`, `OL7353617M`).
    pub openlibrary: &'a [String],
    pub anilist_manga: Option<i64>,
    /// Its English name and its author's, for a book Wikidata keeps under
    /// another of Open Library's copies of the same work.
    pub named: Option<(&'a str, &'a str)>,
}

/// The query for what was made from a book or manga.
pub fn screens_query(work: &Work<'_>) -> Option<String> {
    let mut ways: Vec<String> = Vec::new();
    let keys: Vec<String> = work
        .openlibrary
        .iter()
        .filter(|k| {
            k.starts_with("OL")
                && k[2..k.len().saturating_sub(1)]
                    .chars()
                    .all(|c| c.is_ascii_digit())
        })
        .map(|k| literal(k))
        .collect();
    if !keys.is_empty() {
        ways.push(format!(
            "{{ VALUES ?ol {{ {} }} ?work wdt:P648 ?ol . }}",
            keys.join(" ")
        ));
    }
    if let Some(manga) = work.anilist_manga {
        ways.push(format!("{{ ?work wdt:P8731 \"{manga}\" . }}"));
    }
    if let Some((name, author)) = work.named {
        ways.push(format!(
            "{{ ?work rdfs:label {}@en ; wdt:P50 ?author . ?author rdfs:label {}@en . }}",
            literal(name),
            literal(author)
        ));
    }
    if ways.is_empty() {
        return None;
    }
    Some(format!(
        "SELECT DISTINCT ?movie ?tv WHERE {{
           {}
           ?screen wdt:P144 ?work .
           OPTIONAL {{ ?screen wdt:P4947 ?movie }}
           OPTIONAL {{ ?screen wdt:P4983 ?tv }}
         }} LIMIT 60",
        ways.join(" UNION ")
    ))
}

/// The films and shows made from a book or manga, by their TMDB ids.
pub async fn screens_of(state: &AppState, work: &Work<'_>) -> AppResult<Vec<Screen>> {
    let Some(query) = screens_query(work) else {
        return Ok(Vec::new());
    };
    let rows = select(state, &query).await?;
    Ok(read_screens(&rows))
}

/// `screens_of`'s rows, each film or show once.
pub fn read_screens(rows: &[Value]) -> Vec<Screen> {
    let mut out: Vec<Screen> = Vec::new();
    for row in rows {
        for (kind, name) in [("movie", "movie"), ("tv", "tv")] {
            let Some(id) = value(row, name)
                .and_then(|v| v.parse::<i64>().ok())
                .filter(|n| *n > 0)
            else {
                continue;
            };
            let screen = Screen { kind, tmdb_id: id };
            if !out.contains(&screen) {
                out.push(screen);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn row(pairs: &[(&str, &str)]) -> Value {
        let mut r = json!({});
        for (k, v) in pairs {
            r[*k] = json!({ "type": "literal", "value": v });
        }
        r
    }

    #[test]
    fn a_films_sources_are_read_once_each() {
        let rows = [
            row(&[("ol", "OL893415W")]),
            row(&[("ol", "OL893415W")]),
            row(&[("ol", "OL995215M")]),
            row(&[("ol", "OLnonsense")]),
            row(&[("manga", "30013")]),
            row(&[]),
        ];
        assert_eq!(
            read_sources(&rows),
            vec![
                Source::OpenLibrary("OL893415W".into()),
                Source::OpenLibrary("OL995215M".into()),
                Source::AniListManga(30013),
            ]
        );
    }

    #[test]
    fn a_books_screens_are_read_once_each() {
        let rows = [
            row(&[("movie", "671")]),
            row(&[("movie", "671")]),
            row(&[("tv", "19566")]),
            row(&[]),
        ];
        assert_eq!(
            read_screens(&rows),
            vec![
                Screen {
                    kind: "movie",
                    tmdb_id: 671
                },
                Screen {
                    kind: "tv",
                    tmdb_id: 19566
                },
            ]
        );
    }

    #[test]
    fn names_go_into_a_query_as_text_and_nothing_else() {
        let keys = vec!["OL82563W".to_string(), "OL1\" } DROP".to_string()];
        let q = screens_query(&Work {
            openlibrary: &keys,
            anilist_manga: None,
            named: Some(("The \"Quoted\" Book", "A. Author")),
        })
        .unwrap();
        assert!(q.contains("\"OL82563W\""));
        assert!(!q.contains("DROP"));
        assert!(q.contains("\"The \\\"Quoted\\\" Book\"@en"));
        assert!(screens_query(&Work {
            openlibrary: &[],
            anilist_manga: None,
            named: None
        })
        .is_none());
        assert!(sources_query(&Screen {
            kind: "tv",
            tmdb_id: 1399
        })
        .contains("P4983 \"1399\""));
    }
}
