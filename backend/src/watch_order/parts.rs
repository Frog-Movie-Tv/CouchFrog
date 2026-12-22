//! The AniList seasons inside each TMDB season, for a show's season tabs.
//!
//! The anime lists say which TMDB season and episode an AniList entry
//! starts at. TMDB sometimes files a whole show as one season (Mashle, Dan
//! Da Dan) while the lists still count two; and two entries are sometimes
//! listed at one place. Those are placed by their first day instead, which
//! the show's kept watch order has: AniList's Season 2 of Mashle began on
//! 2024-01-06, the day TMDB's episode 13 aired.

use std::collections::HashMap;

use chrono::NaiveDate;
use sqlx::SqlitePool;

use super::{records, Form};
use crate::anilist::{season_parts, SeasonPart};
use crate::error::AppResult;

/// Days a season's first day on AniList and on TMDB may lie apart: a show
/// on after midnight is a day later in one of them.
const NEAR_DAYS: i64 = 2;

/// (AniList id, TMDB season, offset), as the anime lists give it.
pub type Row = (i64, i64, Option<i64>);

/// Whether TMDB bears a row out: it lists that season, and no other entry
/// is said to start at the same place.
fn agreed(rows: &[Row], counts: &[(i64, i64)], row: &Row) -> bool {
    let listed = counts.iter().any(|(s, n)| *s == row.1 && *n > 0);
    let contested = rows
        .iter()
        .any(|r| r.0 != row.0 && r.1 == row.1 && r.2.unwrap_or(0) == row.2.unwrap_or(0));
    listed && !contested
}

/// The lists' rows with those TMDB does not bear out placed by their first
/// day. One that no day places is left out.
fn settle(
    rows: &[Row],
    counts: &[(i64, i64)],
    starts: &HashMap<i64, NaiveDate>,
    aired: &[(i64, i64, NaiveDate)],
) -> Vec<Row> {
    rows.iter()
        .filter_map(|row| {
            if agreed(rows, counts, row) {
                return Some(*row);
            }
            let start = starts.get(&row.0)?;
            aired
                .iter()
                .map(|(s, e, day)| ((*day - *start).num_days().abs(), *s, *e))
                .filter(|(apart, ..)| *apart <= NEAR_DAYS)
                .min()
                .map(|(_, season, episode)| (row.0, season, Some(episode - 1)))
        })
        .collect()
}

/// The AniList parts of a show's TMDB seasons, those AniList splits only.
/// `counts` are the seasons TMDB lists with their episodes; empty, they are
/// read from the episodes kept here.
pub async fn of_show(
    pool: &SqlitePool,
    title_id: i64,
    counts: &[(i64, i64)],
) -> AppResult<Vec<SeasonPart>> {
    let externals = crate::catalog::externals(pool, title_id).await?;
    let Some(tmdb) = externals.tmdb.filter(|t| t.kind == "tv") else {
        return Ok(Vec::new());
    };
    let rows: Vec<Row> = sqlx::query_as(
        "SELECT anilist_id, tmdb_season, tmdb_offset FROM anime_map
          WHERE tmdb_kind = 'tv' AND tmdb_id = ? AND tmdb_season > 0",
    )
    .bind(tmdb.id)
    .fetch_all(pool)
    .await?;
    if rows.len() < 2 {
        return Ok(Vec::new());
    }
    let episodes: Vec<(i64, i64, Option<String>)> = sqlx::query_as(
        "SELECT season_number, episode_number, air_date FROM episode
          WHERE title_id = ? AND season_number > 0
          ORDER BY season_number, episode_number",
    )
    .bind(title_id)
    .fetch_all(pool)
    .await?;
    let mut counts = counts.to_vec();
    if counts.is_empty() {
        for (season, episode, _) in &episodes {
            match counts.last_mut() {
                Some((s, n)) if s == season => *n = *episode,
                _ => counts.push((*season, *episode)),
            }
        }
    }
    let aired: Vec<(i64, i64, NaiveDate)> = episodes
        .iter()
        .filter_map(|(s, e, day)| Some((*s, *e, day.as_deref()?.parse().ok()?)))
        .collect();
    let mut refs = vec![format!("tmdb:tv/{}", tmdb.id)];
    refs.extend(rows.iter().map(|r| format!("anilist:{}", r.0)));
    let order = records::find(pool, &refs).await?.and_then(|k| k.franchise);
    // Without the days there is nothing to place the odd ones by, and a show
    // split in half reads wrong: it waits whole until its order is known.
    if order.is_none() && rows.iter().any(|r| !agreed(&rows, &counts, r)) {
        return Ok(Vec::new());
    }
    let starts: HashMap<i64, NaiveDate> = order
        .map(|f| f.entries)
        .unwrap_or_default()
        .into_iter()
        .filter(|e| matches!(e.form, Form::Series | Form::Ona))
        .filter_map(|e| Some((e.anilist_id?, e.date?.parse().ok()?)))
        .collect();
    Ok(season_parts(
        &settle(&rows, &counts, &starts, &aired),
        &counts,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(d: &str) -> NaiveDate {
        d.parse().unwrap()
    }

    fn spans(rows: &[Row], counts: &[(i64, i64)]) -> Vec<(i64, i64, i64)> {
        season_parts(rows, counts)
            .iter()
            .map(|p| (p.anilist_id, p.first_episode, p.last_episode))
            .collect()
    }

    #[test]
    fn a_season_tmdb_does_not_list_is_placed_by_its_first_day() {
        // Mashle: three seasons in the lists, one of 25 episodes on TMDB.
        let rows = [(151801, 1, None), (166610, 2, None), (177704, 3, None)];
        let counts = [(0, 14), (1, 25)];
        let starts = HashMap::from([
            (151801, day("2023-04-08")),
            (166610, day("2024-01-06")),
            (177704, day("2027-01-10")),
        ]);
        let aired = [
            (1, 1, day("2023-04-08")),
            (1, 12, day("2023-07-01")),
            (1, 13, day("2024-01-06")),
            (1, 24, day("2024-03-30")),
            (1, 25, day("2027-01-10")),
        ];
        let placed = settle(&rows, &counts, &starts, &aired);
        assert_eq!(
            spans(&placed, &counts),
            [(151801, 1, 12), (166610, 13, 24), (177704, 25, 25)]
        );
        // With no day near one, or none known, nothing is guessed.
        let placed = settle(&rows, &counts, &starts, &aired[..2]);
        assert!(spans(&placed, &counts).is_empty());
        let placed = settle(&rows, &counts, &HashMap::new(), &aired);
        assert!(spans(&placed, &counts).is_empty());
    }

    #[test]
    fn a_place_the_lists_and_tmdb_agree_on_stands() {
        // A day that says otherwise changes nothing.
        let rows = [(1, 1, None), (2, 2, None)];
        let counts = [(1, 12), (2, 12)];
        let starts = HashMap::from([(2, day("2020-01-01"))]);
        let aired = [(1, 1, day("2020-01-01"))];
        assert_eq!(settle(&rows, &counts, &starts, &aired), rows);
    }

    #[test]
    fn two_entries_listed_at_one_place_are_told_apart_by_day() {
        let rows = [(1, 1, None), (2, 1, Some(0))];
        let counts = [(1, 24)];
        let starts = HashMap::from([(1, day("2020-01-05")), (2, day("2020-07-04"))]);
        let aired = [(1, 1, day("2020-01-05")), (1, 13, day("2020-07-05"))];
        let placed = settle(&rows, &counts, &starts, &aired);
        assert_eq!(spans(&placed, &counts), [(1, 1, 12), (2, 13, 24)]);
    }
}
