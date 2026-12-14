//! Wikidata: which film or show was made from which book or manga.
//!
//! Wikidata says a film is "based on" (P144) a work, and gives the film its
//! TMDB id (P4947 for films, P4983 for shows) and the work its Open Library
//! id (P648) or AniList manga id (P8731). What is read here is ids, and a
//! work's English name and author only to find it at Open Library when
//! Wikidata gives no id (a series, such as A Song of Ice and Fire, whose
//! first volume is taken instead, or a work with no Open Library id at all)
//! or to check the one it gives. Pictures and the names shown come from
//! TMDB, Open Library and AniList as everywhere else.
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
    /// A work Wikidata gives no id for: found at Open Library by its name.
    Named,
}

/// A source with the name and author Wikidata gives its work, which check an
/// Open Library id (Wikidata can point at another language's copy) and find
/// a work it gives no id for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    pub source: Source,
    pub name: Option<String>,
    pub author: Option<String>,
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
    // A series has no id of its own, but its volumes do: the first of them
    // (by its number in the series, else the earliest) stands for it. Comics
    // other than manga, characters and teams (the Avengers) and companies
    // (Marvel Comics) are what a film draws on, not a book it was made from:
    // Open Library has only unrelated books by those names.
    format!(
        "SELECT ?work ?ol ?manga ?name ?author ?part ?partOl ?ord ?date WHERE {{
           ?screen wdt:{property} \"{id}\" ; wdt:P144 ?work .
           FILTER (EXISTS {{ ?work wdt:P8731 [] }} || NOT EXISTS {{ ?work wdt:P31/wdt:P279* wd:Q1004 }})
           FILTER NOT EXISTS {{ ?work wdt:P31/wdt:P279* wd:Q14897293 }}
           FILTER NOT EXISTS {{ ?work wdt:P31/wdt:P279* wd:Q43229 }}
           OPTIONAL {{ ?work wdt:P648 ?ol }}
           OPTIONAL {{ ?work wdt:P8731 ?manga }}
           OPTIONAL {{ ?work rdfs:label ?name FILTER (lang(?name) = \"en\") }}
           OPTIONAL {{ ?work wdt:P50 ?a . ?a rdfs:label ?author FILTER (lang(?author) = \"en\") }}
           OPTIONAL {{
             ?work p:P527 ?st . ?st ps:P527 ?part . ?part wdt:P648 ?partOl .
             OPTIONAL {{ ?st pq:P1545 ?ord }}
             OPTIONAL {{ ?part wdt:P577 ?date }}
           }}
         }} LIMIT 120",
        id = screen.tmdb_id
    )
}

/// What a film or show was made from: books by their Open Library ids, manga
/// by their AniList ids, and a work with neither by its name.
pub async fn sources_of(state: &AppState, screen: &Screen) -> AppResult<Vec<Found>> {
    let rows = select(state, &sources_query(screen)).await?;
    Ok(read_sources(&rows))
}

fn open_library(key: &str) -> Option<Source> {
    (key.starts_with("OL") && (key.ends_with('W') || key.ends_with('M')))
        .then(|| Source::OpenLibrary(key.to_string()))
}

/// `sources_of`'s rows, each source once: a work's own ids, else its first
/// volume's, else its name.
pub fn read_sources(rows: &[Value]) -> Vec<Found> {
    // Rows in the order the works first come.
    let mut works: Vec<&str> = Vec::new();
    for row in rows {
        let work = value(row, "work").unwrap_or("");
        if !works.contains(&work) {
            works.push(work);
        }
    }
    let mut out: Vec<Found> = Vec::new();
    let push = |found: Found, out: &mut Vec<Found>| {
        if found.source == Source::Named || !out.iter().any(|f| f.source == found.source) {
            out.push(found);
        }
    };
    for work in works {
        let rows: Vec<&Value> = rows
            .iter()
            .filter(|r| value(r, "work").unwrap_or("") == work)
            .collect();
        let name = rows
            .iter()
            .find_map(|r| value(r, "name"))
            .map(str::to_string);
        let author = rows
            .iter()
            .find_map(|r| value(r, "author"))
            .map(str::to_string);
        let found = |source| Found {
            source,
            name: name.clone(),
            author: author.clone(),
        };
        let mut own: Vec<Source> = Vec::new();
        for row in &rows {
            let ids = [
                value(row, "ol").and_then(open_library),
                value(row, "manga")
                    .and_then(|m| m.parse().ok())
                    .filter(|m: &i64| *m > 0)
                    .map(Source::AniListManga),
            ];
            for id in ids.into_iter().flatten() {
                if !own.contains(&id) {
                    own.push(id);
                }
            }
        }
        if !own.is_empty() {
            for id in own {
                push(found(id), &mut out);
            }
            continue;
        }
        // The first volume: numbered one, else the lowest number, else the
        // earliest published.
        let first = rows
            .iter()
            .filter_map(|r| {
                let id = value(r, "partOl").and_then(open_library)?;
                let ord = value(r, "ord").and_then(|o| o.trim().parse::<u32>().ok());
                let date = value(r, "date").unwrap_or("9999").to_string();
                Some((ord.unwrap_or(u32::MAX), date, id))
            })
            .min_by(|a, b| a.0.cmp(&b.0).then(a.1.cmp(&b.1)));
        if let Some((_, _, id)) = first {
            // The volume's own name is Open Library's to give.
            push(
                Found {
                    source: id,
                    name: None,
                    author: author.clone(),
                },
                &mut out,
            );
        } else if name.is_some() {
            push(found(Source::Named), &mut out);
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
            row(&[("work", "Q1"), ("ol", "OL893415W"), ("name", "Dune")]),
            row(&[("work", "Q1"), ("ol", "OL893415W")]),
            row(&[("work", "Q2"), ("ol", "OL995215M")]),
            row(&[("work", "Q3"), ("ol", "OLnonsense")]),
            row(&[("work", "Q4"), ("manga", "30013")]),
            row(&[]),
        ];
        let sources: Vec<Source> = read_sources(&rows).into_iter().map(|f| f.source).collect();
        assert_eq!(
            sources,
            vec![
                Source::OpenLibrary("OL893415W".into()),
                Source::OpenLibrary("OL995215M".into()),
                Source::AniListManga(30013),
            ]
        );
        assert_eq!(read_sources(&rows)[0].name.as_deref(), Some("Dune"));
    }

    #[test]
    fn a_series_stands_by_its_first_volume_and_a_bare_work_by_its_name() {
        // A Song of Ice and Fire: no id, five volumes numbered.
        let rows = [
            row(&[
                ("work", "Q45875"),
                ("name", "A Song of Ice and Fire"),
                ("author", "George R. R. Martin"),
                ("partOl", "OL1955906W"),
                ("ord", "5"),
            ]),
            row(&[("work", "Q45875"), ("partOl", "OL257939W"), ("ord", "2")]),
            row(&[("work", "Q45875"), ("partOl", "OL257943W"), ("ord", "1")]),
        ];
        let found = read_sources(&rows);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].source, Source::OpenLibrary("OL257943W".into()));
        assert_eq!(found[0].author.as_deref(), Some("George R. R. Martin"));
        // The Witcher: volumes without numbers, the earliest first.
        let rows = [
            row(&[("work", "Q1"), ("partOl", "OL2W"), ("date", "1993-01-01")]),
            row(&[("work", "Q1"), ("partOl", "OL1W"), ("date", "1992-01-01")]),
        ];
        assert_eq!(
            read_sources(&rows)[0].source,
            Source::OpenLibrary("OL1W".into())
        );
        // The 100: a book series with no id anywhere.
        let rows = [row(&[
            ("work", "Q16547557"),
            ("name", "The 100"),
            ("author", "Kass Morgan"),
        ])];
        let found = read_sources(&rows);
        assert_eq!(found[0].source, Source::Named);
        assert_eq!(found[0].name.as_deref(), Some("The 100"));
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
