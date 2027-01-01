//! The awards a film, a show or a person won or was nominated for, as
//! Wikidata keeps them: "award received" (P166) and "nominated for" (P1411),
//! each with its day (P585), and on a title who it went to (P1346, P2453) or
//! on a person the work it was for (P1686). A title is found by its TMDB id
//! (P4947, P4983) and a person by theirs (P4985), so nothing is matched by
//! name and nobody is guessed from the credits.
//!
//! Called accolades here because `awards` is Frog's own badges.
//!
//! An answer is kept a week in the shared cache, an empty one too, so a
//! title is asked about once a week however often its page is opened.

use chrono::Utc;
use serde::Serialize;
use serde_json::{json, Value};

use crate::clock::Stamp;
use crate::error::AppResult;
use crate::state::AppState;
use crate::wikidata::{select, value};

const KEEP_DAYS: i64 = 7;

/// Whose awards: a film, a show or a person, by TMDB id.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Subject {
    Movie(i64),
    Show(i64),
    Person(i64),
}

impl Subject {
    /// Wikidata's property for this kind of TMDB id, and the id.
    fn id(self) -> (&'static str, i64) {
        match self {
            Subject::Movie(id) => ("P4947", id),
            Subject::Show(id) => ("P4983", id),
            Subject::Person(id) => ("P4985", id),
        }
    }

    fn key(self) -> String {
        let (property, id) = self.id();
        format!("accolades:{property}:{id}")
    }
}

/// Who an award went to on a title's page, or the work it was for on a
/// person's: a name, and a TMDB id where Wikidata has one, to link it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Named {
    pub name: String,
    /// `person`, `movie` or `tv`, with `id`; neither when Wikidata has no id.
    pub kind: Option<&'static str>,
    pub id: Option<i64>,
}

/// One win or nomination.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Accolade {
    /// "Academy Award" of "Academy Award for Best Picture".
    pub body: String,
    /// "Best Picture"; empty for an award that is its own name (Palme d'Or).
    pub category: String,
    pub year: Option<i32>,
    pub won: bool,
    pub with: Vec<Named>,
}

// Both properties in one pattern: a UNION of the two timed out at Wikidata
// (60 s, 2026-12-31), this answers in under a second.
const HOW: &str =
    "VALUES (?p ?ps ?how) { (p:P166 ps:P166 \"won\") (p:P1411 ps:P1411 \"nominated\") }";
// Many names are kept only as "mul" (any language) since 2026, not "en".
const LABELS: &str = "SERVICE wikibase:label { bd:serviceParam wikibase:language \"en,mul\" }";

/// The query for what the subject's own item says.
pub fn own_query(subject: Subject) -> String {
    let (property, id) = subject.id();
    let with = match subject {
        Subject::Person(_) => "pq:P1686",
        _ => "pq:P1346|pq:P2453",
    };
    format!(
        "SELECT ?how ?award ?awardLabel ?date ?with ?withLabel ?person ?movie ?tv WHERE {{
           ?subject wdt:{property} \"{id}\" ; ?p ?st .
           {HOW}
           ?st ?ps ?award .
           OPTIONAL {{ ?st pq:P585 ?date }}
           OPTIONAL {{
             ?st {with} ?with .
             OPTIONAL {{ ?with wdt:P4985 ?person }}
             OPTIONAL {{ ?with wdt:P4947 ?movie }}
             OPTIONAL {{ ?with wdt:P4983 ?tv }}
           }}
           {LABELS}
         }} LIMIT 500"
    )
}

/// The query for what people's items say they won for this title. Most of a
/// film's awards are kept there, on the director's and the actors' items.
pub fn for_work_query(subject: Subject) -> Option<String> {
    if matches!(subject, Subject::Person(_)) {
        return None;
    }
    let (property, id) = subject.id();
    Some(format!(
        "SELECT ?how ?award ?awardLabel ?date ?with ?withLabel ?person WHERE {{
           ?subject wdt:{property} \"{id}\" .
           ?st pq:P1686 ?subject .
           {HOW}
           ?st ?ps ?award .
           ?with ?p ?st .
           OPTIONAL {{ ?st pq:P585 ?date }}
           OPTIONAL {{ ?with wdt:P4985 ?person }}
           {LABELS}
         }} LIMIT 500"
    ))
}

/// A label Wikidata could not give: the label service answers the item's own
/// id (`Q123`) for an item with no English name.
fn unnamed(label: &str) -> bool {
    label.len() > 1 && label.starts_with('Q') && label[1..].chars().all(|c| c.is_ascii_digit())
}

/// "Academy Award for Best Picture" as ("Academy Award", "Best Picture").
fn split(label: &str) -> (String, String) {
    match label.split_once(" for ") {
        Some((body, category)) => (body.trim().to_string(), category.trim().to_string()),
        None => (label.trim().to_string(), String::new()),
    }
}

fn named(row: &Value) -> Option<Named> {
    let name = value(row, "withLabel").filter(|n| !unnamed(n))?.trim();
    let id = |field: &str| {
        value(row, field)
            .and_then(|v| v.parse::<i64>().ok())
            .filter(|n| *n > 0)
    };
    let (kind, id) = [("person", "person"), ("movie", "movie"), ("tv", "tv")]
        .into_iter()
        .find_map(|(kind, field)| id(field).map(|id| (Some(kind), Some(id))))
        .unwrap_or((None, None));
    Some(Named {
        name: name.to_string(),
        kind,
        id,
    })
}

/// One award at one ceremony, as its rows are gathered.
struct Group<'a> {
    award: &'a str,
    label: &'a str,
    year: Option<i32>,
    /// The subject itself won or was nominated, with nobody named.
    won: bool,
    nominated: bool,
    /// Everyone named, and whether they won.
    with: Vec<(Named, bool)>,
}

/// The rows of a subject's queries as wins and nominations, each once.
///
/// Wikidata says a win twice (as a nomination and as an award) and on
/// several items (the film's and each winner's), so rows are gathered per
/// award and ceremony and a win takes its nomination's place. A film stands
/// at one ceremony per award, whatever year each row gives (`one_ceremony`:
/// the same Golden Globe was dated 2023 on the actor and 2024 on the film);
/// a show or a person comes back year after year, so there the year tells
/// ceremonies apart.
// shortcut: a ceremony's rows that disagree on the year stay two lines for a
// show or a person; merge near years if that shows up on real pages.
pub fn read(rows: &[Value], one_ceremony: bool) -> Vec<Accolade> {
    let mut groups: Vec<Group> = Vec::new();
    for row in rows {
        let (Some(award), Some(label)) = (value(row, "award"), value(row, "awardLabel")) else {
            continue;
        };
        if unnamed(label) {
            continue;
        }
        let year = value(row, "date")
            .and_then(|d| d.get(..4))
            .and_then(|y| y.parse::<i32>().ok());
        let won = value(row, "how") == Some("won");
        let at = groups
            .iter()
            .position(|g| g.award == award && (one_ceremony || g.year == year));
        let group = match at {
            Some(at) => &mut groups[at],
            None => {
                groups.push(Group {
                    award,
                    label,
                    year,
                    won: false,
                    nominated: false,
                    with: Vec::new(),
                });
                groups.last_mut().expect("just pushed")
            }
        };
        group.year = group.year.max(year);
        match named(row) {
            Some(who) => match group.with.iter_mut().find(|(w, _)| *w == who) {
                Some(known) => known.1 |= won,
                None => group.with.push((who, won)),
            },
            None if won => group.won = true,
            None => group.nominated = true,
        }
    }

    let mut out: Vec<Accolade> = Vec::new();
    for group in groups {
        let (body, category) = split(group.label);
        let line = |won: bool, with: Vec<Named>| Accolade {
            body: body.clone(),
            category: category.clone(),
            year: group.year,
            won,
            with,
        };
        let part = |won: bool| -> Vec<Named> {
            group
                .with
                .iter()
                .filter(|(_, w)| *w == won)
                .map(|(who, _)| who.clone())
                .collect()
        };
        let (winners, nominees) = (part(true), part(false));
        let any_won = group.won || !winners.is_empty();
        if any_won {
            out.push(line(true, winners));
        }
        // Two of a film's actors in one category, one of them winning, are a
        // win and a nomination.
        if !nominees.is_empty() || (group.nominated && !any_won) {
            out.push(line(false, nominees));
        }
    }

    // The award body with the most wins first; in it wins, then the newest.
    let weight = |body: &str| {
        let of_body = out.iter().filter(|a| a.body == body);
        (of_body.clone().filter(|a| a.won).count(), of_body.count())
    };
    let weights: Vec<(usize, usize)> = out.iter().map(|a| weight(&a.body)).collect();
    let mut order: Vec<usize> = (0..out.len()).collect();
    order.sort_by(|&a, &b| {
        let (x, y) = (&out[a], &out[b]);
        weights[b]
            .cmp(&weights[a])
            .then_with(|| x.body.cmp(&y.body))
            .then_with(|| y.won.cmp(&x.won))
            .then_with(|| y.year.cmp(&x.year))
            .then_with(|| x.category.cmp(&y.category))
    });
    order.into_iter().map(|i| out[i].clone()).collect()
}

async fn kept(state: &AppState, key: &str) -> AppResult<Option<Value>> {
    let kept: Option<(Vec<u8>,)> =
        sqlx::query_as("SELECT body FROM tmdb_cache WHERE cache_key = ? AND expires_at > ?")
            .bind(key)
            .bind(Utc::now().stamp())
            .fetch_optional(&state.pool)
            .await?;
    Ok(kept.and_then(|(b,)| crate::tmdb::unpack(&b)))
}

async fn keep(state: &AppState, key: &str, body: &Value) -> AppResult<()> {
    let now = Utc::now();
    sqlx::query(
        "INSERT INTO tmdb_cache (cache_key, body, fetched_at, expires_at) VALUES (?, ?, ?, ?)
         ON CONFLICT (cache_key) DO UPDATE SET
            body = excluded.body, fetched_at = excluded.fetched_at,
            expires_at = excluded.expires_at",
    )
    .bind(key)
    .bind(crate::tmdb::pack(body))
    .bind(now.stamp())
    .bind((now + chrono::Duration::days(KEEP_DAYS)).stamp())
    .execute(&state.pool)
    .await?;
    Ok(())
}

async fn look_up(state: &AppState, subject: Subject) -> AppResult<Value> {
    let mut rows = select(state, &own_query(subject)).await?;
    if let Some(query) = for_work_query(subject) {
        rows.extend(select(state, &query).await?);
    }
    let list = read(&rows, matches!(subject, Subject::Movie(_)));
    let answer = json!({ "awards": list });
    keep(state, &subject.key(), &answer).await?;
    Ok(answer)
}

/// A subject's wins and nominations, as `{ "awards": [...] }`. Never an
/// error for Wikidata's sake: the page stands without them, and the next
/// visit asks again.
pub async fn of(state: &AppState, subject: Subject) -> AppResult<Value> {
    if let Some(found) = kept(state, &subject.key()).await? {
        return Ok(found);
    }
    // In a task of its own, so a visitor who leaves the page does not cut the
    // lookup short and the next one finds it kept.
    let task = {
        let state = state.clone();
        tokio::spawn(async move { look_up(&state, subject).await })
    };
    match task.await {
        Ok(Ok(answer)) => Ok(answer),
        Ok(Err(e)) => {
            tracing::info!(?subject, error = %e, "awards not looked up");
            Ok(json!({ "awards": [] }))
        }
        Err(e) => {
            tracing::warn!(?subject, error = %e, "awards lookup stopped");
            Ok(json!({ "awards": [] }))
        }
    }
}

/// A title's wins and nominations: a film's or a show's by its TMDB id,
/// nothing for a title TMDB does not list.
pub async fn of_title(state: &AppState, title_id: i64) -> AppResult<Value> {
    let external = crate::catalog::externals(&state.pool, title_id).await?;
    let subject = external.tmdb.as_ref().and_then(|t| match t.kind.as_str() {
        "movie" => Some(Subject::Movie(t.id)),
        "tv" => Some(Subject::Show(t.id)),
        _ => None,
    });
    match subject {
        Some(subject) => of(state, subject).await,
        None => Ok(json!({ "awards": [] })),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(pairs: &[(&str, &str)]) -> Value {
        let mut r = json!({});
        for (k, v) in pairs {
            r[*k] = json!({ "value": v });
        }
        r
    }

    const PICTURE: (&str, &str) = ("award", "http://www.wikidata.org/entity/Q102427");
    const PICTURE_NAME: (&str, &str) = ("awardLabel", "Academy Award for Best Picture");
    const ACTOR: (&str, &str) = ("award", "http://www.wikidata.org/entity/Q106291");
    const ACTOR_NAME: (&str, &str) = ("awardLabel", "Academy Award for Best Supporting Actor");

    #[test]
    fn a_win_takes_its_nominations_place_and_names_who_won() {
        let rows = [
            // The film's own item: nominated, then won, nobody named.
            row(&[
                ("how", "nominated"),
                PICTURE,
                PICTURE_NAME,
                ("date", "2024-01-23T00:00:00Z"),
            ]),
            row(&[
                ("how", "won"),
                PICTURE,
                PICTURE_NAME,
                ("date", "2024-03-10T00:00:00Z"),
            ]),
            // The producer's item says the same win, for this film.
            row(&[
                ("how", "won"),
                PICTURE,
                PICTURE_NAME,
                ("date", "2024-03-10T00:00:00Z"),
                ("withLabel", "Emma Thomas"),
                ("person", "556"),
            ]),
            // An award with no English name is left out.
            row(&[
                ("how", "won"),
                ("award", "http://www.wikidata.org/entity/Q1"),
                ("awardLabel", "Q1"),
            ]),
        ];
        let found = read(&rows, true);
        assert_eq!(
            found,
            [Accolade {
                body: "Academy Award".into(),
                category: "Best Picture".into(),
                year: Some(2024),
                won: true,
                with: vec![Named {
                    name: "Emma Thomas".into(),
                    kind: Some("person"),
                    id: Some(556),
                }],
            }]
        );
    }

    #[test]
    fn a_winner_and_a_nominee_of_one_film_are_two_lines() {
        // The Godfather Part II: De Niro won, Strasberg was nominated.
        let rows = [
            row(&[
                ("how", "nominated"),
                ACTOR,
                ACTOR_NAME,
                ("date", "1975-01-01T00:00:00Z"),
                ("withLabel", "Robert De Niro"),
                ("person", "380"),
            ]),
            row(&[
                ("how", "won"),
                ACTOR,
                ACTOR_NAME,
                // Dated a year off on his own item: still the one ceremony.
                ("date", "1974-01-01T00:00:00Z"),
                ("withLabel", "Robert De Niro"),
                ("person", "380"),
            ]),
            row(&[
                ("how", "nominated"),
                ACTOR,
                ACTOR_NAME,
                ("date", "1975-01-01T00:00:00Z"),
                ("withLabel", "Lee Strasberg"),
            ]),
        ];
        let found = read(&rows, true);
        assert_eq!(found.len(), 2);
        assert!(found[0].won && found[0].with[0].name == "Robert De Niro");
        assert_eq!(found[0].year, Some(1975));
        assert!(!found[1].won && found[1].with[0].name == "Lee Strasberg");
        // No TMDB id: a name with nothing to link.
        assert_eq!(found[1].with[0].kind, None);
    }

    #[test]
    fn a_show_is_nominated_year_after_year() {
        let drama = ("award", "http://www.wikidata.org/entity/Q989438");
        let name = (
            "awardLabel",
            "Primetime Emmy Award for Outstanding Drama Series",
        );
        let rows = [
            row(&[
                ("how", "nominated"),
                drama,
                name,
                ("date", "2012-01-01T00:00:00Z"),
            ]),
            row(&[
                ("how", "nominated"),
                drama,
                name,
                ("date", "2013-01-01T00:00:00Z"),
            ]),
            row(&[
                ("how", "won"),
                drama,
                name,
                ("date", "2013-01-01T00:00:00Z"),
            ]),
            row(&[
                ("how", "won"),
                ("award", "http://www.wikidata.org/entity/Q105447"),
                ("awardLabel", "Saturn Awards"),
            ]),
        ];
        let found = read(&rows, false);
        let lines: Vec<(&str, &str, Option<i32>, bool)> = found
            .iter()
            .map(|a| (a.body.as_str(), a.category.as_str(), a.year, a.won))
            .collect();
        assert_eq!(
            lines,
            [
                // One win each: the body with more lines first, its win first.
                (
                    "Primetime Emmy Award",
                    "Outstanding Drama Series",
                    Some(2013),
                    true
                ),
                (
                    "Primetime Emmy Award",
                    "Outstanding Drama Series",
                    Some(2012),
                    false
                ),
                ("Saturn Awards", "", None, true),
            ]
        );
    }

    #[test]
    fn a_person_is_asked_for_the_work_and_a_title_for_who() {
        let person = own_query(Subject::Person(2037));
        assert!(person.contains("wdt:P4985 \"2037\"") && person.contains("pq:P1686 ?with"));
        assert!(for_work_query(Subject::Person(2037)).is_none());
        let film = own_query(Subject::Movie(872585));
        assert!(film.contains("wdt:P4947 \"872585\"") && film.contains("pq:P1346|pq:P2453"));
        let show = for_work_query(Subject::Show(1396)).unwrap();
        assert!(show.contains("wdt:P4983 \"1396\"") && show.contains("pq:P1686 ?subject"));
        // A person's work is linked by its own TMDB id.
        let work = named(&row(&[("withLabel", "Oppenheimer"), ("movie", "872585")])).unwrap();
        assert_eq!((work.kind, work.id), (Some("movie"), Some(872585)));
    }
}
