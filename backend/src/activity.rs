//! What everyone here has been watching and reading, the viewer included, for a
//! row on Home and the Activity page behind it. A manga's chapters read (`chapter_read`)
//! come in as its episodes do: one with no season, its number the chapter.
//! Reading has a second way in: a manga or book added, started or finished
//! (`status_change`) is a card even with no chapter ticked, since a book is
//! often read without one. A day on which more than `BUSY_DAY` titles
//! changed is an import or a first sync, and stays out.
//!
//! This reads one account's diary for another, so what it may touch is narrow on
//! purpose. Only accounts that are switched on and have their profile on
//! (`shown_to`). Only dated watches, because an undated one holds the day it was
//! recorded, not a day anyone watched anything. Only titles still in that
//! library, because taking one out is how a person says it is not to be seen.
//! No notes: no query here selects them and no type here has a field for them.
//!
//! A card is one title on one day, the viewer's day, so the row on Home and
//! the page agree: "2 episodes, today" means two today. Home keeps each
//! person's newest day of a title; the page has every day.
//!
//! Deciding what a run of watches adds up to is `summarise`, on plain values, so
//! it is tested without a database.

use crate::clock::Stamp;
use std::collections::{HashMap, HashSet};

use chrono::{DateTime, Duration, NaiveTime, TimeZone, Utc};
use chrono_tz::Tz;
use serde::Serialize;
use sqlx::SqlitePool;

use crate::error::AppResult;
use crate::store;

/// How far back the row looks.
const WINDOW_DAYS: i64 = 14;
/// The most the row shows. Activity has the rest.
const ROW_LENGTH: usize = 12;
/// More status changes than this on one day is a library being filled, not
/// someone picking up a book.
const BUSY_DAY: i64 = 10;

/// One watch, as `summarise` needs it; `watches` names its columns so.
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct Watch {
    pub title_id: i64,
    pub name: String,
    pub kind: String,
    pub poster_path: Option<String>,
    pub backdrop_path: Option<String>,
    pub watched_at: String,
    pub is_rewatch: bool,
    pub season: Option<i64>,
    pub episode: Option<i64>,
    /// The last regular episode of its show.
    pub last_episode: bool,
    /// The last episode its season lists (not specials).
    pub season_end: bool,
    /// The show or film stands as completed in that library.
    pub completed: bool,
    /// Not a watch but a manga or book moved to this status: planned,
    /// watching or completed.
    pub status: Option<String>,
    /// How many chapters or pages one row of reading is.
    pub span: i64,
    /// A book read by the page (`catalog::BY_PAGE`).
    pub by_page: bool,
    /// The volume of a manga this chapter is the last of, in the printing
    /// they follow (`crate::volumes`).
    pub volume: Option<i64>,
    /// That printing's name, when it is not the manga's own volumes.
    pub edition: Option<String>,
    /// A light novel, which is of kind `manga`.
    pub light_novel: bool,
}

/// What a person did with a title.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Did {
    Finished,
    Watched,
    Rewatched,
    /// A manga or book begun, with no chapter ticked that day.
    Started,
    /// A manga or book put on the list to read.
    Planned,
}

/// The title a card is about.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Title {
    pub id: i64,
    pub kind: String,
    pub name: String,
    pub poster_path: Option<String>,
    pub backdrop_path: Option<String>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub light_novel: bool,
}

/// One title's worth of watching by one person. Newest first.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Summary {
    pub title: Title,
    pub did: Did,
    /// How many episodes; zero for a film.
    pub episodes: usize,
    /// Which one, when there was just the one.
    pub season: Option<i64>,
    pub episode: Option<i64>,
    /// The first and last chapter of a manga or issue of a comic read, when
    /// it was several in a row: "chapters 45 to 48".
    #[serde(skip_serializing_if = "Option::is_none")]
    pub range: Option<(i64, i64)>,
    /// When the newest of them was.
    pub at: String,
    /// The season whose last episode was among them, the latest when more
    /// than one: "completed season 2". Never for a rewatch or a finished show.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub finished_season: Option<i64>,
    /// A book read by the page: `episodes` counts pages.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub by_page: bool,
    /// The volumes of a manga or comic finished that day, in order: "finished
    /// volume 3". Only on the card that says so (`steps`).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub volumes: Vec<i64>,
    /// The printing those are of, when it is not the manga's own volumes.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub edition: Option<String>,
}

/// The day a moment falls on in `zone`, as YYYY-MM-DD; the date as written
/// when it cannot be read as a moment.
fn day_of(at: &str, zone: Tz) -> String {
    DateTime::parse_from_rfc3339(at).map_or_else(
        |_| at.get(..10).unwrap_or(at).to_string(),
        |m| m.with_timezone(&zone).date_naive().to_string(),
    )
}

/// The moment the day after `at`'s day begins in `zone`, as RFC 3339: every
/// watch of that day comes before it.
fn end_of_day(at: &str, zone: Tz) -> Option<String> {
    let day = DateTime::parse_from_rfc3339(at)
        .ok()?
        .with_timezone(&zone)
        .date_naive()
        .succ_opt()?;
    let midnight = zone
        .from_local_datetime(&day.and_time(NaiveTime::MIN))
        .earliest()?;
    Some(midnight.with_timezone(&Utc).stamp())
}

/// Add up one person's watches, newest first, into a card per title per day
/// in `zone`, newest first, each with its day.
fn by_day(watches: &[Watch], zone: Tz) -> Vec<(String, Summary)> {
    let mut groups: Vec<(String, Vec<&Watch>)> = Vec::new();
    let mut place: HashMap<(String, i64), usize> = HashMap::new();
    for watch in watches {
        let day = day_of(&watch.watched_at, zone);
        let at = *place
            .entry((day.clone(), watch.title_id))
            .or_insert_with(|| {
                groups.push((day, Vec::new()));
                groups.len() - 1
            });
        groups[at].1.push(watch);
    }
    groups
        .into_iter()
        .flat_map(|(day, group)| {
            steps(&group)
                .into_iter()
                .map(move |card| (day.clone(), card))
        })
        .collect()
}

/// A day of one title, newest first. For most it is one card. A manga or a
/// comic is told in the order it was read: the chapters, the volume they
/// finished, the chapters after it, and the whole of it completed.
fn steps(group: &[&Watch]) -> Vec<Summary> {
    let newest = group[0];
    let mut read: Vec<&Watch> = group
        .iter()
        .copied()
        .filter(|w| w.status.is_none())
        .collect();
    if !matches!(newest.kind.as_str(), "manga" | "comic") || read.is_empty() {
        return vec![summary(group)];
    }
    // As they were read; many marked in one press share a moment.
    read.sort_by(|a, b| (&a.watched_at, a.episode).cmp(&(&b.watched_at, b.episode)));
    let after = read
        .iter()
        .rposition(|w| w.volume.is_some())
        .map_or(0, |at| at + 1);
    let (upto, after) = read.split_at(after);
    let newest_first = |part: &[&'_ Watch]| -> Vec<Watch> {
        part.iter()
            .rev()
            .map(|w| Watch {
                // Said on a card of its own.
                last_episode: false,
                ..(*w).clone()
            })
            .collect()
    };
    let chapters = |part: &[&Watch]| {
        let part: Vec<Watch> = newest_first(part)
            .into_iter()
            .filter(|w| w.episode.is_some())
            .collect();
        let part: Vec<&Watch> = part.iter().collect();
        (!part.is_empty()).then(|| Summary {
            volumes: Vec::new(),
            edition: None,
            range: in_a_row(&part),
            ..summary(&part)
        })
    };
    let mut out = Vec::new();
    let completed = group
        .iter()
        .any(|w| w.status.as_deref() == Some("completed") || (newest.completed && w.last_episode));
    if completed {
        out.push(Summary {
            did: Did::Finished,
            episodes: 0,
            season: None,
            episode: None,
            volumes: Vec::new(),
            edition: None,
            ..summary(group)
        });
    }
    out.extend(chapters(after));
    if !upto.is_empty() {
        let part = newest_first(upto);
        out.push(Summary {
            episodes: 0,
            episode: None,
            ..summary(&part.iter().collect::<Vec<_>>())
        });
        out.extend(chapters(upto));
    }
    out
}

/// The first and last of chapters read one after the other; nothing for one
/// alone, or with a gap between them.
fn in_a_row(read: &[&Watch]) -> Option<(i64, i64)> {
    let mut numbers: Vec<i64> = read.iter().filter_map(|w| w.episode).collect();
    numbers.sort_unstable();
    numbers.dedup();
    let (first, last) = (*numbers.first()?, *numbers.last()?);
    (last > first && last - first + 1 == numbers.len() as i64).then_some((first, last))
}

/// Add up one person's watches, newest first, into a card per title per day
/// in `zone`.
pub fn summarise(watches: &[Watch], zone: Tz) -> Vec<Summary> {
    by_day(watches, zone).into_iter().map(|(_, s)| s).collect()
}

fn summary(group: &[&Watch]) -> Summary {
    let newest = group[0];
    // A book's sitting is as many pages as it was; everything else is one.
    let episodes: usize = group
        .iter()
        .filter(|w| w.episode.is_some())
        .map(|w| usize::try_from(w.span).unwrap_or(1).max(1))
        .sum();
    // A manga is finished by its last chapter as a show is by its last episode.
    let is_show = newest.kind != "movie";
    let moved = group.iter().find_map(|w| w.status.as_deref());
    let read = group.iter().any(|w| w.status.is_none());
    let did = if group.iter().all(|w| w.is_rewatch) {
        Did::Rewatched
    } else if group
        .iter()
        .any(|w| w.status.as_deref() == Some("completed"))
        || (is_show && newest.completed && group.iter().any(|w| w.last_episode))
    {
        Did::Finished
    } else if read {
        Did::Watched
    } else if moved == Some("planned") {
        Did::Planned
    } else {
        Did::Started
    };
    let one = episodes == 1;
    let mut volumes: Vec<i64> = group.iter().filter_map(|w| w.volume).collect();
    volumes.sort_unstable();
    volumes.dedup();
    let finished_season = (did == Did::Watched)
        .then(|| {
            group
                .iter()
                .filter(|w| w.season_end && !w.is_rewatch)
                .filter_map(|w| w.season)
                .max()
        })
        .flatten();
    Summary {
        title: Title {
            id: newest.title_id,
            kind: newest.kind.clone(),
            name: newest.name.clone(),
            poster_path: newest.poster_path.clone(),
            backdrop_path: newest.backdrop_path.clone(),
            light_novel: newest.light_novel,
        },
        did,
        episodes,
        range: None,
        season: newest.season.filter(|_| one),
        episode: newest.episode.filter(|_| one),
        at: newest.watched_at.clone(),
        finished_season,
        by_page: group.iter().any(|w| w.by_page),
        edition: volumes
            .first()
            .and_then(|_| group.iter().find_map(|w| w.edition.clone())),
        volumes,
    }
}

/// A card as Home draws it. Built field by field: a new column on a watch stays
/// private until someone names it here.
#[derive(Debug, Clone, Serialize)]
pub struct Card {
    pub who: store::Shown,
    #[serde(flatten)]
    pub summary: Summary,
    /// Who they said they watched it with that day, among the people the
    /// viewer may see, the viewer included (`company`).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub with: Vec<store::Shown>,
    /// Whose card it is, which reaches their data; never sent.
    #[serde(skip)]
    pub who_id: i64,
}

/// Fill each card's `with`: who its person said they watched that title
/// with on that day, kept to `people`, the accounts the viewer may see
/// (itself included), so a private profile is never named on a card.
async fn company(
    pool: &SqlitePool,
    cards: &mut [Card],
    people: &[store::ShownAccount],
    zone: Tz,
) -> AppResult<()> {
    for card in cards.iter_mut() {
        let Some((from, to)) = day_bounds(&card.summary.at, zone) else {
            continue;
        };
        let named: Vec<(i64,)> = sqlx::query_as(
            "SELECT DISTINCT x.with_user_id
               FROM watch_with x
               JOIN watch_event w ON w.id = x.watch_event_id AND w.user_id = x.user_id
              WHERE x.user_id = ? AND w.title_id = ? AND w.undated = 0
                AND w.watched_at >= ? AND w.watched_at < ?
              ORDER BY x.with_user_id",
        )
        .bind(card.who_id)
        .bind(card.summary.title.id)
        .bind(&from)
        .bind(&to)
        .fetch_all(pool)
        .await?;
        card.with = named
            .into_iter()
            .filter_map(|(id,)| people.iter().find(|p| p.id == id && id != card.who_id))
            .map(|p| p.shown.clone())
            .collect();
    }
    Ok(())
}

/// The moments the day of `at` in `zone` starts and ends.
fn day_bounds(at: &str, zone: Tz) -> Option<(String, String)> {
    let day = DateTime::parse_from_rfc3339(at)
        .ok()?
        .with_timezone(&zone)
        .date_naive();
    let start = zone
        .from_local_datetime(&day.and_time(NaiveTime::MIN))
        .earliest()?;
    Some((start.with_timezone(&Utc).stamp(), end_of_day(at, zone)?))
}

/// Everyone's cards, newest first, cut to the length of the row.
fn row(mut cards: Vec<Card>) -> Vec<Card> {
    cards.sort_by(|a, b| b.summary.at.cmp(&a.summary.at));
    cards.truncate(ROW_LENGTH);
    cards
}

/// One person's dated watches and reads, newest first: from `from` (when
/// given) up to but not including `to`, at most `limit`. Seen by someone
/// else, their private titles and the kinds they keep out of activity
/// (`crate::privacy`) are left out.
///
/// The last of a season is the last episode Frog lists for it, unless TMDB
/// says a later one of that season is still to air: for a weekly show TMDB
/// often lists only what has aired, and the newest episode read as the
/// season's end every week.
async fn watches(
    pool: &SqlitePool,
    user_id: i64,
    viewer: i64,
    from: Option<&str>,
    to: &str,
    limit: i64,
) -> AppResult<Vec<Watch>> {
    let shares = crate::privacy::shares(pool, user_id).await?;
    let rows: Vec<Watch> = sqlx::query_as(
        "SELECT w.title_id, t.name, t.kind, t.poster_path, t.backdrop_path,
                w.watched_at AS watched_at, w.is_rewatch,
                e.season_number AS season, e.episode_number AS episode,
                COALESCE(e.id = (SELECT f.id FROM episode f
                                  WHERE f.title_id = w.title_id AND f.season_number > 0
                                  ORDER BY f.season_number DESC, f.episode_number DESC
                                  LIMIT 1), 0) AS last_episode,
                COALESCE(e.season_number > 0
                         AND e.episode_number = (SELECT MAX(f.episode_number) FROM episode f
                                                  WHERE f.title_id = w.title_id
                                                    AND f.season_number = e.season_number)
                         AND (t.next_air_season IS NULL OR t.next_air_episode IS NULL
                              OR t.next_air_season <> e.season_number
                              OR t.next_air_episode <= e.episode_number), 0) AS season_end,
                l.status = 'completed' AS completed, NULL AS status, 1 AS span,
                0 AS by_page, NULL AS volume, NULL AS edition,
                t.light_novel AS light_novel
           FROM watch_event w
           JOIN title t ON t.id = w.title_id
           JOIN library_entry l ON l.title_id = w.title_id AND l.user_id = w.user_id
           LEFT JOIN episode e ON e.id = w.episode_id
          WHERE w.user_id = ?1 AND w.undated = 0
            AND (?2 IS NULL OR w.watched_at >= ?2) AND w.watched_at < ?3
            AND (?6 = ?1 OR (l.private = 0 AND CASE t.kind WHEN 'movie' THEN ?7
                                   WHEN 'tv' THEN ?8 ELSE ?9 END))
         UNION ALL
         SELECT r.title_id, t.name, t.kind, t.poster_path, t.backdrop_path, r.read_at, 0,
                NULL, r.chapter, COALESCE(r.chapter >= COALESCE(NULLIF(t.episode_count, 0), t.pages), 0), 0,
                l.status = 'completed', NULL, r.span,
                t.kind = 'book' AND COALESCE(t.episode_count, 0) = 0,
                (SELECT v.volume FROM manga_volume v
                  WHERE v.title_id = r.title_id AND v.edition = l.edition AND v.last = r.chapter),
                (SELECT e.name FROM manga_edition e
                  WHERE e.title_id = r.title_id AND e.edition = l.edition), t.light_novel
           FROM chapter_read r
           JOIN title t ON t.id = r.title_id
           JOIN library_entry l ON l.title_id = r.title_id AND l.user_id = r.user_id
          WHERE r.user_id = ?1 AND (?2 IS NULL OR r.read_at >= ?2) AND r.read_at < ?3
            AND (?6 = ?1 OR (l.private = 0 AND CASE t.kind WHEN 'movie' THEN ?7
                                   WHEN 'tv' THEN ?8 ELSE ?9 END))
         UNION ALL
         -- Volumes ticked by hand: how many chapters they held is not known.
         SELECT v.title_id, t.name, t.kind, t.poster_path, t.backdrop_path, v.read_at, 0,
                NULL, NULL, 0, 0, l.status = 'completed', NULL, 0, 0, v.volume,
                (SELECT e.name FROM manga_edition e
                  WHERE e.title_id = v.title_id AND e.edition = v.edition), t.light_novel
           FROM volume_read v
           JOIN title t ON t.id = v.title_id
           JOIN library_entry l ON l.title_id = v.title_id AND l.user_id = v.user_id
          WHERE v.user_id = ?1 AND v.read_at IS NOT NULL
            AND (?2 IS NULL OR v.read_at >= ?2) AND v.read_at < ?3
            AND (?6 = ?1 OR (l.private = 0 AND ?9))
         UNION ALL
         SELECT s.title_id, t.name, t.kind, t.poster_path, t.backdrop_path, s.at, 0,
                NULL, NULL, 0, 0, l.status = 'completed', s.to_status, 0, 0, NULL, NULL,
                t.light_novel
           FROM status_change s
           JOIN title t ON t.id = s.title_id AND t.kind IN ('manga', 'book', 'comic')
           JOIN library_entry l ON l.title_id = s.title_id AND l.user_id = s.user_id
          WHERE s.user_id = ?1 AND s.to_status IN ('planned', 'watching', 'completed')
            AND (?2 IS NULL OR s.at >= ?2) AND s.at < ?3
            AND (?6 = ?1 OR (l.private = 0 AND CASE t.kind WHEN 'movie' THEN ?7
                                   WHEN 'tv' THEN ?8 ELSE ?9 END))
            -- The busy days once, not each day counted again for every change
            -- on it: a day of 12,000 changes took seven seconds that way.
            AND substr(s.at, 1, 10) NOT IN (
                SELECT substr(d.at, 1, 10) FROM status_change d
                 WHERE d.user_id = ?1 GROUP BY 1 HAVING COUNT(*) > ?5)
          ORDER BY watched_at DESC
          LIMIT ?4",
    )
    .bind(user_id)
    .bind(from)
    .bind(to)
    .bind(limit)
    .bind(BUSY_DAY)
    .bind(viewer)
    .bind(shares.films)
    .bind(shares.shows)
    .bind(shares.reading)
    .fetch_all(pool)
    .await?;
    Ok(rows)
}

/// Whose watching the viewer sees: their own, whatever their profile says, then
/// everyone they may see.
async fn people(pool: &SqlitePool, viewer: i64) -> AppResult<Vec<store::ShownAccount>> {
    let mut people = vec![store::myself(pool, viewer).await?];
    people.extend(store::shown_to(pool, viewer).await?);
    unmuted(pool, viewer, people).await
}

/// Leave out whoever the viewer muted.
async fn unmuted(
    pool: &SqlitePool,
    viewer: i64,
    mut people: Vec<store::ShownAccount>,
) -> AppResult<Vec<store::ShownAccount>> {
    let muted = crate::privacy::muted_ids(pool, viewer).await?;
    people.retain(|p| !muted.contains(&p.id));
    Ok(people)
}

/// Whose watches Activity's page reads: only the people the viewer follows,
/// or everyone they may see, themselves included.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Who {
    #[default]
    Everyone,
    Following,
}

async fn people_for(
    pool: &SqlitePool,
    viewer: i64,
    who: Who,
) -> AppResult<Vec<store::ShownAccount>> {
    match who {
        Who::Following => unmuted(pool, viewer, store::shown_to(pool, viewer).await?).await,
        Who::Everyone => {
            let mut people = vec![store::myself(pool, viewer).await?];
            people.extend(store::shown_to_everyone(pool, viewer).await?);
            unmuted(pool, viewer, people).await
        }
    }
}

/// The row for one viewer: themselves and everyone they may see, each
/// person's newest day of each title.
pub async fn feed(pool: &SqlitePool, viewer: i64) -> AppResult<Vec<Card>> {
    let zone = crate::announce::time_zone(pool, viewer).await;
    let now = Utc::now();
    let from = (now - Duration::days(WINDOW_DAYS)).stamp();
    let to = (now + Duration::seconds(1)).stamp();
    let mut cards = Vec::new();
    let people = people(pool, viewer).await?;
    for person in &people {
        let watches = watches(pool, person.id, viewer, Some(&from), &to, i64::MAX).await?;
        let mut shown = HashSet::new();
        cards.extend(
            summarise(&watches, zone)
                .into_iter()
                .filter(|s| shown.insert(s.title.id))
                .map(|summary| Card {
                    who: person.shown.clone(),
                    summary,
                    with: Vec::new(),
                    who_id: person.id,
                }),
        );
    }
    let mut cards = row(cards);
    company(pool, &mut cards, &people, zone).await?;
    Ok(cards)
}

/// Watches read at first for one person's page of Activity: a page of 40
/// cards rarely needs more. Grown fourfold while a day may be cut short.
const PAGE_WATCHES: i64 = 400;
/// The most cards one title's day is told in (`steps`).
const STEPS_MOST: usize = 4;
/// The most read for one person's page, however long their days.
const MOST_WATCHES: i64 = 25_600;

/// Everything everyone the viewer may see has watched, all of it, a title a
/// day per card in the viewer's zone, newest first, `limit` at a time before
/// `before`. The second value is where the next page starts, when there is
/// one.
pub async fn everything(
    pool: &SqlitePool,
    viewer: i64,
    who: Who,
    before: Option<&str>,
    limit: usize,
) -> AppResult<(Vec<Card>, Option<String>)> {
    let zone = crate::announce::time_zone(pool, viewer).await;
    // Read to the end of the day `before` falls on, so its card is whole.
    let to = before
        .and_then(|b| end_of_day(b, zone))
        .unwrap_or_else(|| "9999".into());
    let mut cards = Vec::new();
    let people = people_for(pool, viewer, who).await?;
    for person in &people {
        let mut want = PAGE_WATCHES;
        loop {
            let watches = watches(pool, person.id, viewer, None, &to, want).await?;
            let cut = watches.len() as i64 == want;
            let oldest = watches.last().map(|w| day_of(&w.watched_at, zone));
            let mut found: Vec<Summary> = by_day(&watches, zone)
                .into_iter()
                // The oldest day read may go on past what was read.
                .filter(|(day, _)| !cut || Some(day) != oldest.as_ref())
                .map(|(_, s)| s)
                .filter(|s| before.is_none_or(|b| s.at.as_str() < b))
                .collect();
            if found.len() > limit || !cut || want >= MOST_WATCHES {
                // And those told of the same moment as the last (`steps`).
                found.truncate(limit + STEPS_MOST);
                cards.extend(found.into_iter().map(|summary| Card {
                    who: person.shown.clone(),
                    summary,
                    with: Vec::new(),
                    who_id: person.id,
                }));
                break;
            }
            want *= 4;
        }
    }
    cards.sort_by(|a, b| b.summary.at.cmp(&a.summary.at));
    // The next page starts before a moment, so cards of one moment are never
    // parted: what was left of them would be on neither page.
    let mut page = limit.min(cards.len());
    while page > 0 && page < cards.len() && cards[page].summary.at == cards[page - 1].summary.at {
        page += 1;
    }
    let next = (page > 0 && cards.len() > page).then(|| cards[page - 1].summary.at.clone());
    cards.truncate(page);
    company(pool, &mut cards, &people, zone).await?;
    Ok((cards, next))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn film(id: i64, name: &str, at: &str) -> Watch {
        Watch {
            title_id: id,
            name: name.into(),
            kind: "movie".into(),
            poster_path: None,
            backdrop_path: None,
            watched_at: at.into(),
            is_rewatch: false,
            season: None,
            episode: None,
            last_episode: false,
            season_end: false,
            completed: true,
            status: None,
            span: 1,
            by_page: false,
            volume: None,
            edition: None,
            light_novel: false,
        }
    }

    fn moved(id: i64, name: &str, to: &str, at: &str) -> Watch {
        Watch {
            kind: "book".into(),
            completed: to == "completed",
            status: Some(to.into()),
            ..film(id, name, at)
        }
    }

    #[test]
    fn a_book_begun_or_wanted_is_a_card_of_its_own() {
        let utc: Tz = "UTC".parse().unwrap();
        let started = summarise(&[moved(1, "Dune", "watching", "2026-12-01T10:00:00Z")], utc);
        assert_eq!(started[0].did, Did::Started);
        assert_eq!(started[0].episodes, 0);
        let wanted = summarise(&[moved(1, "Dune", "planned", "2026-12-01T10:00:00Z")], utc);
        assert_eq!(wanted[0].did, Did::Planned);
        let done = summarise(
            &[moved(1, "Dune", "completed", "2026-12-01T10:00:00Z")],
            utc,
        );
        assert_eq!(done[0].did, Did::Finished);
    }

    #[test]
    fn chapters_read_the_day_a_book_began_say_what_was_read() {
        let utc: Tz = "UTC".parse().unwrap();
        let read = Watch {
            kind: "book".into(),
            episode: Some(3),
            completed: false,
            ..film(1, "Dune", "2026-12-01T11:00:00Z")
        };
        let cards = summarise(
            &[read, moved(1, "Dune", "watching", "2026-12-01T10:00:00Z")],
            utc,
        );
        assert_eq!(cards.len(), 1);
        assert_eq!(cards[0].did, Did::Watched);
        assert_eq!(cards[0].episodes, 1);
    }

    #[test]
    fn a_day_of_chapters_says_which_volumes_it_finished() {
        let read = |chapter: i64, volume: Option<i64>| Watch {
            kind: "manga".into(),
            episode: Some(chapter),
            completed: false,
            volume,
            ..film(1, "Monster", "2026-12-01T11:00:00Z")
        };
        let day = [read(17, None), read(16, Some(2)), read(8, Some(1))];
        let cards = summarise(&day, Tz::UTC);
        assert_eq!(cards.len(), 3);
        assert_eq!((cards[0].episodes, cards[0].episode), (1, Some(17)));
        assert!(cards[0].volumes.is_empty());
        assert_eq!((cards[1].episodes, &cards[1].volumes[..]), (0, &[1, 2][..]));
        assert_eq!((cards[2].episodes, cards[2].range), (2, None), "8 and 16");
        let day = [read(17, None)];
        assert!(summarise(&day, Tz::UTC)[0].volumes.is_empty());
    }

    /// Chapters, the volume they finished, the chapters after it, and then
    /// the manga completed: newest first, one card each.
    #[test]
    fn a_manga_is_told_in_the_order_it_was_read() {
        let read = |chapter: i64, volume: Option<i64>, minute: i64| Watch {
            kind: "manga".into(),
            episode: Some(chapter),
            completed: chapter > 100,
            last_episode: chapter == 162,
            volume,
            ..film(1, "Monster", &format!("2026-12-01T11:{minute:02}:00Z"))
        };
        let day = [
            read(50, None, 9),
            read(49, None, 8),
            read(48, Some(6), 7),
            read(47, None, 6),
            read(46, None, 6),
        ];
        let told: Vec<_> = summarise(&day, Tz::UTC)
            .into_iter()
            .map(|c| (c.did, c.range, c.volumes, c.at[14..16].to_string()))
            .collect();
        assert_eq!(
            told,
            [
                (Did::Watched, Some((49, 50)), vec![], "09".into()),
                (Did::Watched, None, vec![6], "07".into()),
                (Did::Watched, Some((46, 48)), vec![], "07".into()),
            ]
        );
        // The last chapter ends a volume and the manga with it.
        let day = [read(162, Some(18), 9), read(161, None, 9)];
        let told: Vec<_> = summarise(&day, Tz::UTC)
            .into_iter()
            .map(|c| (c.did, c.range, c.volumes))
            .collect();
        assert_eq!(
            told,
            [
                (Did::Finished, None, vec![]),
                (Did::Watched, None, vec![18]),
                (Did::Watched, Some((161, 162)), vec![]),
            ]
        );
        // A volume ticked by hand holds chapters nobody has counted.
        let by_hand = Watch {
            episode: None,
            span: 0,
            ..read(1, Some(3), 9)
        };
        let told = summarise(&[by_hand], Tz::UTC);
        assert_eq!((told.len(), &told[0].volumes[..]), (1, &[3][..]));
    }

    fn episode(id: i64, name: &str, number: i64, at: &str) -> Watch {
        Watch {
            kind: "tv".into(),
            season: Some(1),
            episode: Some(number),
            completed: false,
            ..film(id, name, at)
        }
    }

    #[test]
    fn one_episode_says_which_one() {
        let cards = summarise(&[episode(1, "Dark", 3, "2026-11-01")], Tz::UTC);
        assert_eq!(cards.len(), 1);
        assert_eq!(cards[0].did, Did::Watched);
        assert_eq!(cards[0].episodes, 1);
        assert_eq!((cards[0].season, cards[0].episode), (Some(1), Some(3)));
    }

    #[test]
    fn a_binge_is_one_card_with_a_count() {
        let watches: Vec<Watch> = (1..=6)
            .rev()
            .map(|n| episode(1, "Dark", n, &format!("2026-11-01T2{n}:00:00Z")))
            .collect();
        let cards = summarise(&watches, Tz::UTC);
        assert_eq!(cards.len(), 1);
        assert_eq!(cards[0].episodes, 6);
        assert_eq!((cards[0].season, cards[0].episode), (None, None));
        assert_eq!(cards[0].at, "2026-11-01T26:00:00Z", "the newest of them");
    }

    #[test]
    fn a_show_is_finished_only_by_its_last_episode() {
        let last = Watch {
            last_episode: true,
            completed: true,
            ..episode(1, "Dark", 26, "2026-11-01")
        };
        assert_eq!(
            summarise(std::slice::from_ref(&last), Tz::UTC)[0].did,
            Did::Finished
        );

        // Completed, but this week's watch was a special afterwards.
        let special = Watch {
            completed: true,
            ..episode(1, "Dark", 2, "2026-11-01")
        };
        assert_eq!(summarise(&[special], Tz::UTC)[0].did, Did::Watched);

        // The last episode of a show still going is not the end of it.
        let running = Watch {
            completed: false,
            ..last
        };
        assert_eq!(summarise(&[running], Tz::UTC)[0].did, Did::Watched);
    }

    #[test]
    fn a_season_s_last_episode_completes_that_season() {
        let finale = Watch {
            season: Some(2),
            season_end: true,
            ..episode(1, "Severance", 10, "2026-11-01T22:00:00Z")
        };
        let before = Watch {
            season: Some(2),
            ..episode(1, "Severance", 9, "2026-11-01T21:00:00Z")
        };
        let cards = summarise(&[finale.clone(), before], Tz::UTC);
        assert_eq!(cards[0].did, Did::Watched);
        assert_eq!(cards[0].finished_season, Some(2));

        let mid = summarise(&[episode(1, "Severance", 4, "2026-11-01")], Tz::UTC);
        assert_eq!(mid[0].finished_season, None, "a season part-way");
        let again = Watch {
            is_rewatch: true,
            ..finale.clone()
        };
        assert_eq!(summarise(&[again], Tz::UTC)[0].finished_season, None);
        // The show's own last episode says the show is finished instead.
        let show_end = Watch {
            last_episode: true,
            completed: true,
            ..finale
        };
        let done = summarise(&[show_end], Tz::UTC);
        assert_eq!(done[0].did, Did::Finished);
        assert_eq!(done[0].finished_season, None);
    }

    #[test]
    fn a_film_is_watched_never_finished() {
        let cards = summarise(&[film(2, "Heat", "2026-11-01")], Tz::UTC);
        assert_eq!(cards[0].did, Did::Watched);
        assert_eq!(cards[0].episodes, 0);
    }

    #[test]
    fn a_rewatch_says_so_unless_something_new_is_in_it() {
        let again = Watch {
            is_rewatch: true,
            ..film(2, "Heat", "2026-11-01")
        };
        assert_eq!(summarise(&[again], Tz::UTC)[0].did, Did::Rewatched);

        let finale = Watch {
            is_rewatch: true,
            last_episode: true,
            completed: true,
            ..episode(1, "Dark", 26, "2026-11-01T22:00:00Z")
        };
        assert_eq!(
            summarise(std::slice::from_ref(&finale), Tz::UTC)[0].did,
            Did::Rewatched
        );
        let mixed = [
            finale,
            Watch {
                is_rewatch: false,
                ..episode(1, "Dark", 25, "2026-11-01T21:00:00Z")
            },
        ];
        assert_eq!(summarise(&mixed, Tz::UTC)[0].did, Did::Finished);
    }

    /// Two episodes a week apart are two cards, each with its own count: a
    /// card's count is what was watched on its day.
    #[test]
    fn each_day_is_its_own_card() {
        let watches = [
            episode(1, "Black Clover", 7, "2026-11-16T10:00:00Z"),
            episode(1, "Black Clover", 6, "2026-11-09T10:00:00Z"),
        ];
        let cards = summarise(&watches, Tz::UTC);
        assert_eq!(cards.len(), 2);
        assert_eq!((cards[0].episodes, cards[0].episode), (1, Some(7)));
        assert_eq!((cards[1].episodes, cards[1].episode), (1, Some(6)));
    }

    /// The day is the viewer's: 23:30 and 00:30 in Brussels are two days,
    /// though both fall on one day in UTC.
    #[test]
    fn a_day_is_the_viewers_day() {
        let watches = [
            episode(1, "Dark", 2, "2026-11-15T23:30:00Z"), // 00:30 Monday
            episode(1, "Dark", 1, "2026-11-15T22:30:00Z"), // 23:30 Sunday
        ];
        assert_eq!(summarise(&watches, Tz::UTC).len(), 1);
        let brussels: Tz = "Europe/Brussels".parse().unwrap();
        assert_eq!(summarise(&watches, brussels).len(), 2);
        assert_eq!(day_of("2026-11-15T23:30:00Z", brussels), "2026-11-16");
        assert_eq!(
            end_of_day("2026-11-15T22:30:00Z", brussels).as_deref(),
            Some("2026-11-15T23:00:00Z"),
            "Sunday ends at midnight in Brussels"
        );
    }

    #[test]
    fn a_large_import_is_a_card_per_title() {
        let watches: Vec<Watch> = (0..200)
            .map(|n| {
                film(
                    n,
                    &format!("Film {n}"),
                    &format!("2026-11-01T00:00:{n:02}Z"),
                )
            })
            .collect();
        let cards = summarise(&watches, Tz::UTC);
        assert_eq!(cards.len(), 200);
        assert_eq!(cards[0].title.name, "Film 0", "in the order they came");
    }

    #[test]
    fn nothing_watched_is_no_cards() {
        assert!(summarise(&[], Tz::UTC).is_empty());
    }

    #[test]
    fn the_row_is_newest_first_and_ends() {
        let cards: Vec<Card> = (0..30)
            .map(|n| Card {
                who: store::Shown {
                    username: "mihai".into(),
                    display_name: None,
                    avatar: None,
                },
                summary: summarise(&[film(n, "Heat", &format!("2026-11-{n:02}"))], Tz::UTC)
                    .remove(0),
                with: Vec::new(),
                who_id: 1,
            })
            .collect();
        let kept = row(cards);
        assert_eq!(kept.len(), ROW_LENGTH);
        assert_eq!(kept[0].summary.at, "2026-11-29");
    }

    /// A card is all that leaves this module, so a field for private text could
    /// only arrive by being added to `Summary` or `Shown`.
    #[test]
    fn what_goes_out_has_no_notes() {
        let card =
            serde_json::to_value(&summarise(&[film(2, "Heat", "2026-11-01")], Tz::UTC)[0]).unwrap();
        let keys: Vec<&String> = card.as_object().unwrap().keys().collect();
        assert!(!keys.iter().any(|k| k.contains("note")), "{keys:?}");
    }
}
