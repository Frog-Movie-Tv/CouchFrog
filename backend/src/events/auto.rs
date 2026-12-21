//! Events that make themselves. Every few hours the worker reads two of
//! TMDB's lists for this instance's region (`FROG_REGION`): the films in
//! cinemas now (`/movie/now_playing`) and those coming to cinemas within
//! the countdown's reach (`/discover/movie` by regional release day). The
//! most popular of each become events; every film on the now-playing list
//! keeps its event going (`in_cinemas_at`), so a film's event and its badge
//! last as long as it is in cinemas. An event an administrator took away
//! stays away (`records::mark_removed`).
//!
//! `ranked` and `next_to_try` are the decision, on plain values.

use chrono::{DateTime, Duration, NaiveDate, Utc};
use serde_json::Value;
use std::collections::{HashMap, HashSet};

use super::records;
use super::SHOWS_FROM_DAYS;
use crate::catalog::{self, ExternalId};
use crate::error::AppResult;
use crate::state::AppState;

/// How often TMDB's lists are read.
pub const LIST_HOURS: i64 = 6;
/// The most popular films in cinemas that get an event.
pub const IN_CINEMAS: usize = 5;
/// The most anticipated films coming to cinemas that get a countdown.
pub const COMING: usize = 3;
/// Below this TMDB popularity a film in cinemas is too little known for an
/// event, however few others there are this week.
pub const MIN_POPULARITY: f64 = 25.0;
/// The same for a film still to come, which TMDB rates far lower until it
/// opens: on 2026-12-19 the most anticipated in Belgium stood at 23 and
/// the tenth in cinemas at 31.
pub const MIN_COMING_POPULARITY: f64 = 10.0;
/// Pages of the now-playing list read to know what is still in cinemas
/// (twenty films a page); only the first decides what gets an event.
const NOW_PAGES: i64 = 3;
/// How many films that turn out to get no event (a re-release whose day
/// here is years back, a film with no day here) are passed over per wanted
/// event before a list is left for the next reading. Each costs a call.
const PASSED_OVER: usize = 2;

/// One film as TMDB lists it.
#[derive(Debug, Clone, PartialEq)]
pub struct Listed {
    pub tmdb_id: i64,
    pub popularity: f64,
    pub day: Option<NaiveDate>,
    pub adult: bool,
}

/// The films of one page of a TMDB list.
pub fn read_list(page: &Value) -> Vec<Listed> {
    page["results"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|r| {
            Some(Listed {
                tmdb_id: r["id"].as_i64()?,
                popularity: r["popularity"].as_f64().unwrap_or(0.0),
                day: r["release_date"]
                    .as_str()
                    .and_then(|d| NaiveDate::parse_from_str(d, "%Y-%m-%d").ok()),
                adult: r["adult"].as_bool().unwrap_or(false),
            })
        })
        .collect()
}

/// The films that may get an event, the most popular first: those out
/// now above `MIN_POPULARITY`, and those coming above
/// `MIN_COMING_POPULARITY`.
/// A film on both lists (an early preview) counts as in cinemas. The
/// coming list is TMDB's answer for this region's release days already;
/// a film's `day` there is its first release anywhere, so it is not read
/// here (`make::automatic` checks the day it opens here).
pub fn ranked<'a>(now: &'a [Listed], coming: &'a [Listed]) -> (Vec<&'a Listed>, Vec<&'a Listed>) {
    let fit = |floor: f64| move |l: &&Listed| !l.adult && l.popularity >= floor;
    let mut out: Vec<&Listed> = Vec::new();
    let mut by_pop: Vec<&Listed> = now.iter().filter(fit(MIN_POPULARITY)).collect();
    by_pop.sort_by(|a, b| b.popularity.total_cmp(&a.popularity));
    for l in by_pop {
        if !out.iter().any(|o| o.tmdb_id == l.tmdb_id) {
            out.push(l);
        }
    }
    let mut soon: Vec<&Listed> = coming
        .iter()
        .filter(fit(MIN_COMING_POPULARITY))
        .filter(|l| !now.iter().any(|n| n.tmdb_id == l.tmdb_id))
        .collect();
    soon.sort_by(|a, b| b.popularity.total_cmp(&a.popularity));
    (out, soon)
}

/// The first choice: the `IN_CINEMAS` most popular out now and the
/// `COMING` most popular of those coming. What `events_check` prints; the
/// worker goes further down a list when one of these gets no event
/// (`next_to_try`).
pub fn pick<'a>(now: &'a [Listed], coming: &'a [Listed]) -> Vec<&'a Listed> {
    let (out, soon) = ranked(now, coming);
    let mut picked: Vec<&Listed> = out.into_iter().take(IN_CINEMAS).collect();
    picked.extend(soon.into_iter().take(COMING));
    picked
}

/// The next film of a ranked list to make an event for, until `wanted` of
/// the list have one. `standing` are the films with an event (true) and
/// those whose event an administrator took away (false): the first counts,
/// the second stays away and leaves its place to the next film. `refused`
/// are the films tried in this reading that got none: at Christmas the
/// most popular films in cinemas are re-releases, which used up the five
/// places and left Home with one event.
pub fn next_to_try<'a>(
    ranked: &[&'a Listed],
    wanted: usize,
    standing: &HashMap<i64, bool>,
    refused: &HashSet<i64>,
) -> Option<&'a Listed> {
    if refused.len() >= wanted * PASSED_OVER {
        return None;
    }
    let mut have = 0;
    for l in ranked {
        if have == wanted {
            return None;
        }
        match standing.get(&l.tmdb_id) {
            Some(true) => have += 1,
            Some(false) => {}
            None if refused.contains(&l.tmdb_id) => {}
            None => return Some(l),
        }
    }
    None
}

/// Whether TMDB's lists are due again.
pub fn due(listed_at: Option<DateTime<Utc>>, now: DateTime<Utc>) -> bool {
    listed_at.is_none_or(|at| now - at >= Duration::hours(LIST_HOURS))
}

pub async fn now_playing(state: &AppState) -> AppResult<Vec<Listed>> {
    let region = state.tmdb.region().to_string();
    let mut out = Vec::new();
    for page in 1..=NOW_PAGES {
        let v = state
            .tmdb
            .fetch(
                "/movie/now_playing",
                &[("region", region.clone()), ("page", page.to_string())],
            )
            .await?;
        let found = read_list(&v);
        let last = v["total_pages"].as_i64().unwrap_or(1) <= page;
        out.extend(found);
        if last {
            break;
        }
    }
    Ok(out)
}

pub async fn coming(state: &AppState, today: NaiveDate) -> AppResult<Vec<Listed>> {
    let reach = today + Duration::days(SHOWS_FROM_DAYS);
    let v = state
        .tmdb
        .fetch(
            "/discover/movie",
            &[
                ("region", state.tmdb.region().to_string()),
                ("with_release_type", "2|3".into()),
                ("release_date.gte", (today + Duration::days(1)).to_string()),
                ("release_date.lte", reach.to_string()),
                ("sort_by", "popularity.desc".into()),
                ("include_adult", "false".into()),
            ],
        )
        .await?;
    Ok(read_list(&v))
}

/// The worker's turn, every `LIST_HOURS`: read the lists, keep the events
/// there are up to date and make the ones that are missing.
pub async fn refresh_if_due(state: &AppState) -> AppResult<()> {
    let pool = &state.pool;
    let now = Utc::now();
    if !state.tmdb.is_configured() || !due(records::listed_at(pool).await?, now) {
        return Ok(());
    }
    records::set_listed_at(pool).await?;
    let playing = now_playing(state).await?;
    let soon = coming(state, now.date_naive()).await?;
    tracing::info!(
        in_cinemas = playing.len(),
        coming = soon.len(),
        "TMDB's lists for events were read"
    );

    // Every event of a film TMDB lists: its popularity, and whether it is
    // in cinemas, which is what keeps a film's event going.
    let mut listed: HashMap<i64, (f64, bool)> = HashMap::new();
    for l in &soon {
        listed.insert(l.tmdb_id, (l.popularity, false));
    }
    for l in &playing {
        listed.insert(l.tmdb_id, (l.popularity, true));
    }
    let mut have: HashMap<i64, bool> = HashMap::new();
    for row in records::all(pool).await? {
        let Some(title_id) = row.title_id else {
            continue;
        };
        let Some(t) = catalog::externals(pool, title_id).await?.tmdb else {
            continue;
        };
        if t.kind != "movie" || row.season.is_some() {
            continue;
        }
        have.insert(t.id, !row.removed);
        if let Some((pop, in_cinemas)) = listed.get(&t.id) {
            records::set_listed(pool, row.id, Some(*pop), *in_cinemas).await?;
        }
    }

    let (out_now, to_come) = ranked(&playing, &soon);
    for (list, wanted, in_cinemas) in [(out_now, IN_CINEMAS, true), (to_come, COMING, false)] {
        let mut refused: HashSet<i64> = HashSet::new();
        while let Some(l) = next_to_try(&list, wanted, &have, &refused) {
            if made(state, l, in_cinemas).await? {
                have.insert(l.tmdb_id, true);
            } else {
                refused.insert(l.tmdb_id);
            }
        }
    }
    Ok(())
}

/// One film's event made, when it gets one.
async fn made(state: &AppState, l: &Listed, in_cinemas: bool) -> AppResult<bool> {
    let pool = &state.pool;
    let id = ExternalId::tmdb("movie", l.tmdb_id);
    let title_id = match catalog::find(pool, &id).await? {
        Some(found) => found,
        None => match catalog::ensure(state, &id).await {
            Ok((found, ..)) => found,
            Err(e) => {
                tracing::warn!(tmdb = l.tmdb_id, error = %e, "a film for an event could not be read");
                return Ok(false);
            }
        },
    };
    Ok(
        match super::make::automatic(state, title_id, l.popularity, in_cinemas).await {
            Ok(Some(slug)) => {
                tracing::info!(event = %slug, "an event made itself");
                true
            }
            Ok(None) => false,
            Err(e) => {
                tracing::warn!(title = title_id, error = %e, "an event could not be made");
                false
            }
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn film(id: i64, popularity: f64, day: &str) -> Listed {
        Listed {
            tmdb_id: id,
            popularity,
            day: NaiveDate::parse_from_str(day, "%Y-%m-%d").ok(),
            adult: false,
        }
    }

    #[test]
    fn the_most_popular_in_cinemas_and_coming_get_events() {
        let now: Vec<Listed> = (1..=8)
            .map(|i| film(i, 30.0 + i as f64, "2026-12-10"))
            .collect();
        let coming = vec![
            film(100, 90.0, "2027-01-10"),
            film(101, 12.0, "2027-01-20"),
            film(102, 9.0, "2027-01-20"),
            film(103, 30.0, "2027-01-20"),
            film(104, 20.0, "2027-01-20"),
        ];
        let picked: Vec<i64> = pick(&now, &coming).iter().map(|l| l.tmdb_id).collect();
        assert_eq!(picked, vec![8, 7, 6, 5, 4, 100, 103, 104]);
    }

    #[test]
    fn little_known_and_adult_films_get_none() {
        let mut adult = film(2, 400.0, "2026-12-10");
        adult.adult = true;
        let now = vec![film(1, 3.0, "2026-12-10"), adult];
        assert!(pick(&now, &[]).is_empty());
    }

    #[test]
    fn a_film_already_in_cinemas_gets_no_countdown() {
        let now = vec![film(1, 50.0, "2026-12-18")];
        let coming = vec![film(1, 50.0, "2027-01-02"), film(4, 40.0, "2027-01-05")];
        let picked: Vec<i64> = pick(&now, &coming).iter().map(|l| l.tmdb_id).collect();
        assert_eq!(picked, vec![1, 4]);
    }

    #[test]
    fn a_film_that_gets_no_event_leaves_its_place_to_the_next() {
        let now: Vec<Listed> = (1..=9)
            .map(|i| film(i, 30.0 + i as f64, "2026-12-10"))
            .collect();
        let (list, _) = ranked(&now, &[]);
        let mut standing: HashMap<i64, bool> = HashMap::new();
        let mut refused: HashSet<i64> = HashSet::new();
        // 9 and 8 are re-releases: tried, and refused by the day they
        // opened. 7 was taken away by an administrator.
        standing.insert(7, false);
        let mut made = Vec::new();
        while let Some(l) = next_to_try(&list, IN_CINEMAS, &standing, &refused) {
            if l.tmdb_id >= 8 {
                refused.insert(l.tmdb_id);
            } else {
                standing.insert(l.tmdb_id, true);
                made.push(l.tmdb_id);
            }
        }
        assert_eq!(made, vec![6, 5, 4, 3, 2]);
    }

    #[test]
    fn events_already_standing_count_toward_the_five() {
        let now: Vec<Listed> = (1..=9)
            .map(|i| film(i, 30.0 + i as f64, "2026-12-10"))
            .collect();
        let (list, _) = ranked(&now, &[]);
        let standing: HashMap<i64, bool> = [9, 8, 7, 6, 5].into_iter().map(|i| (i, true)).collect();
        assert!(next_to_try(&list, IN_CINEMAS, &standing, &HashSet::new()).is_none());
    }

    #[test]
    fn a_list_of_nothing_but_refusals_is_left_for_the_next_reading() {
        let now: Vec<Listed> = (1..=40)
            .map(|i| film(i, 30.0 + i as f64, "2026-12-10"))
            .collect();
        let (list, _) = ranked(&now, &[]);
        let standing = HashMap::new();
        let mut refused: HashSet<i64> = HashSet::new();
        while let Some(l) = next_to_try(&list, IN_CINEMAS, &standing, &refused) {
            refused.insert(l.tmdb_id);
        }
        assert_eq!(refused.len(), IN_CINEMAS * PASSED_OVER);
    }

    #[test]
    fn the_lists_are_read_every_few_hours() {
        let now = Utc::now();
        assert!(due(None, now));
        assert!(!due(Some(now - Duration::hours(1)), now));
        assert!(due(Some(now - Duration::hours(LIST_HOURS)), now));
    }

    #[test]
    fn a_list_page_is_read() {
        let v = serde_json::json!({ "results": [
            { "id": 7, "popularity": 41.5, "release_date": "2026-12-16", "adult": false },
            { "id": 8, "release_date": "" },
            { "title": "no id" },
        ]});
        let l = read_list(&v);
        assert_eq!(l.len(), 2);
        assert_eq!(l[0], film(7, 41.5, "2026-12-16"));
        assert_eq!(l[1].day, None);
    }
}
