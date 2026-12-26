//! What a title's page says about everyone here and about its episodes as a
//! whole: how many accounts keep it, watch it now and have finished it, and
//! each season's episodes with TMDB's scores, for the ratings grid and the
//! season rows.
//!
//! The counts are across accounts on purpose and name nobody, the viewer's
//! own copy left out: the page says that already. A title kept
//! private, an account whose library is hidden, one switched off and one not
//! yet confirmed are all left out, so a count never says more than the
//! profiles already do.

use serde::Serialize;
use sqlx::SqlitePool;

use crate::error::AppResult;

/// How many accounts here hold a title, and how.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize)]
pub struct Keepers {
    pub kept: i64,
    pub watching: i64,
    pub finished: i64,
}

pub async fn count(pool: &SqlitePool, viewer: i64, title_id: i64) -> AppResult<Keepers> {
    // One row whatever matched: the sums hold NULL over nothing.
    let (kept, watching, finished): (i64, Option<i64>, Option<i64>) = sqlx::query_as(
        "SELECT COUNT(*),
                SUM(l.status = 'watching'),
                SUM(l.status = 'completed')
           FROM library_entry l
           JOIN app_user u ON u.id = l.user_id
          WHERE l.title_id = ? AND l.user_id <> ? AND l.private = 0
            AND u.disabled = 0 AND u.email_verified_at IS NOT NULL
            AND (',' || u.profile_hides || ',') NOT LIKE '%,library,%'",
    )
    .bind(title_id)
    .bind(viewer)
    .fetch_one(pool)
    .await?;
    Ok(Keepers {
        kept,
        watching: watching.unwrap_or(0),
        finished: finished.unwrap_or(0),
    })
}

/// One episode as the ratings grid draws it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Cell {
    pub episode: i64,
    pub name: Option<String>,
    /// TMDB's score out of ten, when it has one and the episode is out: a
    /// few people score an episode nobody has seen.
    pub score: Option<f64>,
    pub aired: bool,
    pub watched: bool,
}

/// One season of the grid: its episodes, what is out and watched of them,
/// and the average of the scores it has.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SeasonRow {
    pub season: i64,
    pub episodes: Vec<Cell>,
    pub aired: i64,
    pub watched: i64,
    pub average: Option<f64>,
}

/// The average of the scores there are, to one decimal.
pub fn average(scores: impl Iterator<Item = f64>) -> Option<f64> {
    let (sum, n) = scores.fold((0.0, 0), |(s, n), x| (s + x, n + 1));
    (n > 0).then(|| (sum / n as f64 * 10.0).round() / 10.0)
}

/// (season, episode, name, score, aired, watched)
type CellRow = (i64, i64, Option<String>, Option<f64>, bool, bool);

/// A show's regular seasons, each episode with its score and, for a viewer
/// signed in, whether they watched it. Specials stay out, as in every count.
pub async fn seasons(pool: &SqlitePool, viewer: i64, title_id: i64) -> AppResult<Vec<SeasonRow>> {
    let rows: Vec<CellRow> = sqlx::query_as(concat!(
        "SELECT e.season_number, e.episode_number, e.name, e.tmdb_vote,
                ",
        crate::released!(),
        ",
                EXISTS (SELECT 1 FROM watch_event w
                         WHERE w.user_id = ?1 AND w.episode_id = e.id)
           FROM episode e
          WHERE e.title_id = ?2 AND e.season_number > 0
          ORDER BY e.season_number, e.episode_number"
    ))
    .bind(viewer)
    .bind(title_id)
    .fetch_all(pool)
    .await?;
    let mut out: Vec<SeasonRow> = Vec::new();
    for (season, episode, name, score, aired, watched) in rows {
        if out.last().is_none_or(|s| s.season != season) {
            out.push(SeasonRow {
                season,
                episodes: Vec::new(),
                aired: 0,
                watched: 0,
                average: None,
            });
        }
        let row = out.last_mut().expect("pushed above");
        row.aired += i64::from(aired);
        row.watched += i64::from(watched);
        row.episodes.push(Cell {
            episode,
            name,
            score: score.filter(|_| aired),
            aired,
            watched,
        });
    }
    for row in &mut out {
        row.average = average(row.episodes.iter().filter_map(|c| c.score));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_season_averages_only_the_scores_it_has() {
        assert_eq!(average([8.0, 9.0, 8.6].into_iter()), Some(8.5));
        assert_eq!(average(std::iter::empty()), None);
    }
}
