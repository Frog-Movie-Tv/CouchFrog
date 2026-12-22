//! Wikidata: which film or show was made from which book or manga, and
//! which books make up a series Open Library does not know.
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
    /// Wikidata lists more than one Open Library record for this work. They
    /// are not always copies of one book: the novel Dune carries Dune
    /// Messiah's record too, so each must bear the work's own name.
    pub several: bool,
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
    // Open Library has only unrelated books by those names. So are games and
    // toys (video games, their series and franchises, board games, toys and
    // toylines): Arcane read "Based on the book League of Legends", an art
    // book of that name.
    format!(
        "SELECT ?work ?ol ?manga ?name ?author ?part ?partOl ?ord ?date WHERE {{
           ?screen wdt:{property} \"{id}\" ; wdt:P144 ?work .
           FILTER (EXISTS {{ ?work wdt:P8731 [] }} || NOT EXISTS {{ ?work wdt:P31/wdt:P279* wd:Q1004 }})
           FILTER NOT EXISTS {{ ?work wdt:P31/wdt:P279* wd:Q14897293 }}
           FILTER NOT EXISTS {{ ?work wdt:P31/wdt:P279* wd:Q43229 }}
           FILTER NOT EXISTS {{ ?work wdt:P31 ?game . VALUES ?game {{ wd:Q7889 wd:Q7058673 wd:Q141546978 wd:Q131436 wd:Q11422 wd:Q57663626 }} }}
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
        let found = |source, several| Found {
            source,
            name: name.clone(),
            author: author.clone(),
            several,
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
            let several = own
                .iter()
                .filter(|s| matches!(s, Source::OpenLibrary(_)))
                .count()
                > 1;
            for id in own {
                push(found(id, several), &mut out);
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
                    several: false,
                },
                &mut out,
            );
        } else if name.is_some() {
            push(found(Source::Named, false), &mut out);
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
        // A work that lists other Open Library records beside this one may
        // be another book (Dune also carries Dune Messiah's record, which
        // made every Dune film an adaptation of Dune Messiah): it counts
        // only when it bears this book's name.
        let same_name = match work.named {
            Some((name, _)) => format!(" || EXISTS {{ ?work rdfs:label {}@en }}", literal(name)),
            None => String::new(),
        };
        ways.push(format!(
            "{{ VALUES ?ol {{ {keys} }} ?work wdt:P648 ?ol .
               FILTER (NOT EXISTS {{ ?work wdt:P648 ?other . FILTER (?other NOT IN ({list})) }}{same_name}) }}",
            keys = keys.join(" "),
            list = keys.join(", "),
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

/// A series Wikidata names a book part of (P179), with its English name and
/// how many works it holds.
#[derive(Debug, Clone, PartialEq)]
pub struct Series {
    /// Its item, `Q` and digits.
    pub id: String,
    pub name: String,
    pub size: i64,
}

/// A book of a series, by its Open Library work, and its place there
/// (P1545, "series ordinal") when Wikidata gives one.
#[derive(Debug, Clone, PartialEq)]
pub struct Member {
    pub series: String,
    pub work: i64,
    pub place: Option<f64>,
}

/// An Open Library work key as a number: `OL5738148W` is 5738148.
fn work_number(key: &str) -> Option<i64> {
    key.strip_prefix("OL")?.strip_suffix('W')?.parse().ok()
}

/// An item's id from its address: `http://www.wikidata.org/entity/Q268100`
/// is `Q268100`, and anything that is not `Q` and digits is nothing.
fn item_id(uri: &str) -> Option<String> {
    let id = uri.rsplit('/').next()?;
    (id.len() > 1 && id.starts_with('Q') && id[1..].chars().all(|c| c.is_ascii_digit()))
        .then(|| id.to_string())
}

/// The query for the series these works are part of: each series' English
/// name and how many works it holds, so a publisher's line of thousands is
/// known before its books are asked for.
pub fn series_query(works: &[i64]) -> Option<String> {
    if works.is_empty() {
        return None;
    }
    let keys: Vec<String> = works.iter().map(|w| format!("\"OL{w}W\"")).collect();
    Some(format!(
        "SELECT ?series ?label (COUNT(DISTINCT ?member) AS ?size) WHERE {{
           VALUES ?ol {{ {} }}
           ?work wdt:P648 ?ol ; wdt:P179 ?series .
           ?series rdfs:label ?label . FILTER(LANG(?label) = \"en\")
           ?member wdt:P179 ?series .
         }} GROUP BY ?series ?label",
        keys.join(" ")
    ))
}

/// `series_query`'s rows, each series once.
pub fn read_series(rows: &[Value]) -> Vec<Series> {
    let mut out: Vec<Series> = Vec::new();
    for row in rows {
        let (Some(id), Some(name)) = (value(row, "series").and_then(item_id), value(row, "label"))
        else {
            continue;
        };
        let size = value(row, "size").and_then(|s| s.parse().ok()).unwrap_or(0);
        if !out.iter().any(|s| s.id == id) {
            out.push(Series {
                id,
                name: name.trim().to_string(),
                size,
            });
        }
    }
    out
}

/// The query for every book of these series that has an Open Library work,
/// with its place.
pub fn members_query(series: &[Series]) -> Option<String> {
    let ids: Vec<String> = series
        .iter()
        .filter_map(|s| item_id(&s.id))
        .map(|id| format!("wd:{id}"))
        .collect();
    if ids.is_empty() {
        return None;
    }
    Some(format!(
        "SELECT ?series ?ol ?place WHERE {{
           VALUES ?series {{ {} }}
           ?member p:P179 ?st . ?st ps:P179 ?series .
           ?member wdt:P648 ?ol .
           FILTER(STRSTARTS(?ol, \"OL\") && STRENDS(?ol, \"W\"))
           OPTIONAL {{ ?st pq:P1545 ?place }}
         }}",
        ids.join(" ")
    ))
}

/// `members_query`'s rows, each work once in each series.
pub fn read_members(rows: &[Value]) -> Vec<Member> {
    let mut out: Vec<Member> = Vec::new();
    for row in rows {
        let (Some(series), Some(work)) = (
            value(row, "series").and_then(item_id),
            value(row, "ol").and_then(work_number),
        ) else {
            continue;
        };
        let place = value(row, "place").and_then(|p| p.trim().parse::<f64>().ok());
        match out
            .iter_mut()
            .find(|m| m.series == series && m.work == work)
        {
            // A work listed twice keeps the place it has.
            Some(kept) => kept.place = kept.place.or(place),
            None => out.push(Member {
                series,
                work,
                place,
            }),
        }
    }
    out
}

/// The series these works are part of that hold at most `most` works, and
/// every book of them that has an Open Library work. Two queries.
pub async fn series_of(
    state: &AppState,
    works: &[i64],
    most: i64,
) -> AppResult<(Vec<Series>, Vec<Member>)> {
    let Some(query) = series_query(works) else {
        return Ok((Vec::new(), Vec::new()));
    };
    let series: Vec<Series> = read_series(&select(state, &query).await?)
        .into_iter()
        .filter(|s| s.size >= 2 && s.size <= most)
        .collect();
    let Some(query) = members_query(&series) else {
        return Ok((series, Vec::new()));
    };
    let members = read_members(&select(state, &query).await?);
    Ok((series, members))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_series_and_its_books_are_read_by_their_ids() {
        let rows = [
            row(&[
                ("series", "http://www.wikidata.org/entity/Q268100"),
                ("label", "Mistborn"),
                ("size", "7"),
            ]),
            row(&[
                ("series", "http://www.wikidata.org/entity/Q268100"),
                ("label", "Mistborn"),
                ("size", "7"),
            ]),
            // Not an item: nothing.
            row(&[("series", "http://example.org/x"), ("label", "X")]),
        ];
        assert_eq!(
            read_series(&rows),
            [Series {
                id: "Q268100".into(),
                name: "Mistborn".into(),
                size: 7
            }]
        );
        let rows = [
            row(&[
                ("series", "http://www.wikidata.org/entity/Q268100"),
                ("ol", "OL5738150W"),
                ("place", "2"),
            ]),
            row(&[
                ("series", "http://www.wikidata.org/entity/Q268100"),
                ("ol", "OL5738150W"),
            ]),
            row(&[
                ("series", "http://www.wikidata.org/entity/Q268100"),
                ("ol", "OL16597059W"),
            ]),
            // An edition is not a work.
            row(&[
                ("series", "http://www.wikidata.org/entity/Q268100"),
                ("ol", "OL123M"),
            ]),
        ];
        assert_eq!(
            read_members(&rows),
            [
                Member {
                    series: "Q268100".into(),
                    work: 5738150,
                    place: Some(2.0)
                },
                Member {
                    series: "Q268100".into(),
                    work: 16597059,
                    place: None
                },
            ]
        );
        let query = series_query(&[5738148]).unwrap();
        assert!(query.contains("\"OL5738148W\""), "{query}");
        assert!(series_query(&[]).is_none());
        let query = members_query(&read_series(&[row(&[
            ("series", "http://www.wikidata.org/entity/Q268100"),
            ("label", "Mistborn"),
        ])]))
        .unwrap();
        assert!(query.contains("wd:Q268100"), "{query}");
    }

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
        assert!(read_sources(&rows).iter().all(|f| !f.several));
    }

    #[test]
    fn a_work_with_several_open_library_records_says_so() {
        // Wikidata's Dune on 2026-12-19: three records, one of them Dune
        // Messiah's.
        let rows = [
            row(&[("work", "Q190192"), ("ol", "OL893415W"), ("name", "Dune")]),
            row(&[("work", "Q190192"), ("ol", "OL893527W")]),
            row(&[("work", "Q190192"), ("ol", "OL893461W")]),
            row(&[("work", "Q2"), ("ol", "OL1W"), ("manga", "30013")]),
        ];
        let found = read_sources(&rows);
        assert_eq!(found.len(), 5);
        assert!(found[..3].iter().all(|f| f.several));
        // One record and a manga id are one book each way, not several.
        assert!(found[3..].iter().all(|f| !f.several));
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
        // A work with other records beside the book's own must bear its name.
        assert!(q.contains("?other NOT IN (\"OL82563W\")"));
        assert!(q.contains("|| EXISTS { ?work rdfs:label \"The \\\"Quoted\\\" Book\"@en }"));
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
        // Arcane is made from a video game, Transformers from a toyline.
        let q = sources_query(&Screen {
            kind: "movie",
            tmdb_id: 1858,
        });
        assert!(q.contains("wd:Q7889") && q.contains("wd:Q57663626"));
    }
}
