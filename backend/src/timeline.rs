//! The calendar and the diary: the same watch data read forwards and back,
//! for one account. `routes::timeline` is HTTP only.

use crate::clock::Stamp;
use serde::Serialize;
use serde_json::{json, Value};
use sqlx::SqlitePool;

use crate::error::AppResult;
use crate::release::FOLLOWED;

#[derive(Debug, Serialize)]
pub struct CalendarEntry {
    /// Frog's id for the title.
    pub id: i64,
    pub kind: String,
    pub title: String,
    pub poster_path: Option<String>,
    pub accent: Option<String>,
    pub date: String,
    /// The moment it comes out, when AniList or TVmaze knows the time: the
    /// page moves it to the day that is where the viewer is.
    pub air_at: Option<String>,
    pub season_number: Option<i64>,
    pub episode_number: Option<i64>,
    pub episode_name: Option<String>,
    /// TMDB's `finale` or `mid_season`, for the Calendar's label; a
    /// premiere is read from the numbers.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub episode_type: Option<String>,
    pub watched: bool,
}

/// (kind, title id, name, poster, accent, date, season, episode, ep name, watched, air at,
/// episode type)
type CalendarRow = (
    String,
    i64,
    String,
    Option<String>,
    Option<String>,
    String,
    i64,
    i64,
    Option<String>,
    i64,
    Option<String>,
    Option<String>,
);

/// (title id, show, AniList entry name, poster, accent, premiere, season, offset)
type PremiereRow = (
    i64,
    String,
    String,
    Option<String>,
    Option<String>,
    String,
    Option<i64>,
    i64,
);

/// Episodes of anything followed (`release::FOLLOWED`), plus release dates of
/// films on the watchlist, inside a window.
/// `from` and `to` are inclusive yyyy-mm-dd: compared as plain strings, which
/// sorts correctly and keeps the query index-friendly.
pub async fn calendar(
    pool: &SqlitePool,
    user_id: i64,
    from: &str,
    to: &str,
) -> AppResult<Vec<CalendarEntry>> {
    let episodes: Vec<CalendarRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT t.kind, t.id, t.name, t.poster_path, t.accent_json,
                e.air_date, e.season_number, e.episode_number, e.name,
                (SELECT COUNT(*) FROM watch_event w
                  WHERE w.user_id = ? AND w.episode_id = e.id),
                e.air_at, e.episode_type
           FROM episode e
           JOIN title t ON t.id = e.title_id
           JOIN library_entry l ON l.title_id = t.id AND l.user_id = ?
          WHERE {FOLLOWED}
            AND e.air_date IS NOT NULL
            -- A day either side: a timed episode can fall on the next or the
            -- previous day where the viewer is.
            AND e.air_date >= date(?, '-1 day') AND e.air_date <= date(?, '+1 day')
          ORDER BY e.air_date, t.name, e.season_number, e.episode_number
          LIMIT 600"
    )))
    .bind(user_id)
    .bind(user_id)
    .bind(from)
    .bind(to)
    .fetch_all(pool)
    .await?;

    let keys: Vec<(i64, &str, i64)> = episodes.iter().map(|r| (r.1, r.5.as_str(), r.6)).collect();
    let keep = crate::release::calendar_keeps(&keys);
    let mut entries: Vec<CalendarEntry> = episodes
        .into_iter()
        .zip(keep)
        .filter_map(|(row, keep)| keep.then_some(row))
        .map(
            |(
                kind,
                id,
                title,
                poster,
                accent,
                date,
                season,
                episode,
                ep_name,
                watched,
                air_at,
                episode_type,
            )| {
                CalendarEntry {
                    id,
                    kind,
                    title,
                    poster_path: poster,
                    accent: accent_of(accent.as_deref()),
                    date,
                    air_at,
                    season_number: Some(season),
                    episode_number: Some(episode),
                    episode_name: ep_name,
                    episode_type,
                    watched: watched > 0,
                }
            },
        )
        .collect();

    let films: Vec<FilmRow> = sqlx::query_as(
        "SELECT t.kind, t.id, t.name, t.poster_path, t.accent_json,
                t.release_date AS day
           FROM title t
           JOIN library_entry l ON l.title_id = t.id AND l.user_id = ?
          WHERE t.kind = 'movie'
            AND l.status = 'planned'
            AND t.release_date >= ?
            AND t.release_date <= ?
          ORDER BY day",
    )
    .bind(user_id)
    .bind(from)
    .bind(to)
    .fetch_all(pool)
    .await?;

    entries.extend(
        films
            .into_iter()
            .map(|(kind, id, title, poster, accent, date)| CalendarEntry {
                id,
                kind,
                title,
                poster_path: poster,
                accent: accent_of(accent.as_deref()),
                date,
                air_at: None,
                season_number: None,
                episode_number: None,
                episode_name: None,
                episode_type: None,
                watched: false,
            }),
    );

    // AniList knows premiere dates TMDB has not listed yet: a season that is
    // not on TMDB at all, or not yet with dates. Only whole dates, and only
    // when no episode of the same show is already on that day.
    let premieres: Vec<PremiereRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT t.id, t.name, a.name, t.poster_path, t.accent_json, a.start_date,
                a.season, a.episode_offset
           FROM anilist_entry a
           JOIN title t ON t.id = a.title_id AND t.kind = 'tv'
           JOIN library_entry l ON l.title_id = t.id AND l.user_id = a.user_id
          WHERE a.user_id = ? AND a.state != 'ignored'
            AND {FOLLOWED}
            AND a.media_status = 'NOT_YET_RELEASED'
            AND a.start_date IS NOT NULL
            AND a.start_date >= ? AND a.start_date <= ?"
    )))
    .bind(user_id)
    .bind(from)
    .bind(to)
    .fetch_all(pool)
    .await?;
    for (id, show, season_name, poster, accent, date, season, offset) in premieres {
        let taken = entries.iter().any(|e| e.id == id && e.date == date);
        if taken {
            continue;
        }
        entries.push(CalendarEntry {
            id,
            kind: "tv".into(),
            title: show,
            poster_path: poster,
            accent: accent_of(accent.as_deref()),
            date,
            air_at: None,
            season_number: season,
            episode_number: season.map(|_| offset + 1),
            episode_name: Some(season_name),
            episode_type: None,
            watched: false,
        });
    }

    entries.sort_by(|a, b| a.date.cmp(&b.date));
    Ok(entries)
}

fn accent_of(raw: Option<&str>) -> Option<String> {
    let parsed: serde_json::Value = serde_json::from_str(raw?).ok()?;
    parsed.get("accent")?.as_str().map(str::to_string)
}

/// (kind, title id, name, poster, accent, release date)
type FilmRow = (String, i64, String, Option<String>, Option<String>, String);

/// (day, latest timestamp, kind, title id, name, poster, count, rewatch, imported, film, rating)
type DiaryGroupRow = (
    String,
    String,
    String,
    i64,
    String,
    Option<String>,
    i64,
    i64,
    i64,
    i64,
    Option<f64>,
);

/// (season, episode, name, rewatch)
type DiaryEpisodeRow = (i64, i64, Option<String>, i64);

/// Which entries of a diary to read: those whose title's name holds the words
/// (`?2`), and those of one title (`?3`). Nothing given reads all of it.
#[derive(Debug, Default, Clone)]
pub struct Find {
    pub words: String,
    pub title_id: i64,
}

impl Find {
    pub fn new(words: Option<&str>, title_id: Option<i64>) -> Self {
        Self {
            words: words
                .unwrap_or_default()
                .trim()
                .to_lowercase()
                .replace(['\\', '%', '_'], ""),
            title_id: title_id.unwrap_or(0),
        }
    }
}

/// `Find` as SQL, for title `t`.
const FOUND: &str = "(?2 = '' OR lower(t.name || char(10) || COALESCE(t.original_name, ''))
                                   LIKE '%' || ?2 || '%')
              AND (?3 = 0 OR t.id = ?3)";

/// (kind, title id, name, poster, watches, film, rating)
type UndatedRow = (String, i64, String, Option<String>, i64, bool, Option<f64>);

/// The watches with no date, one entry per title, by name: they belong to no
/// day of the diary, so they are listed after all of them.
pub async fn undated(
    pool: &SqlitePool,
    user_id: i64,
    find: &Find,
    limit: i64,
    offset: i64,
) -> AppResult<Vec<Value>> {
    let rows: Vec<UndatedRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT t.kind, t.id, t.name, t.poster_path, COUNT(*), w.episode_id IS NULL AS film,
                l.rating
           FROM watch_event w
           JOIN title t ON t.id = w.title_id
           JOIN library_entry l ON l.title_id = t.id AND l.user_id = w.user_id
          WHERE w.user_id = ?1 AND w.undated = 1 AND {FOUND}
          GROUP BY t.id, film
          ORDER BY t.name COLLATE NOCASE, t.id
          LIMIT ?4 OFFSET ?5"
    )))
    .bind(user_id)
    .bind(&find.words)
    .bind(find.title_id)
    .bind(limit)
    .bind(offset)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(kind, id, name, poster_path, count, film, rating)| {
            json!({ "id": id, "kind": kind, "title": name, "poster_path": poster_path,
                    "count": count, "film": film, "rating": if film { rating } else { None } })
        })
        .collect())
}

/// Everything watched and read, newest first, one entry per title per day.
///
/// Ticking eight episodes in an evening is one thing that happened, not
/// eight, so episodes of the same show on the same day come back as a single
/// group carrying its episodes. Grouping here rather than in the browser keeps
/// pagination honest: a 135-episode catch-up is one entry, never split across
/// pages. Watches recorded without a date are counted but not listed. A
/// manga's day is its chapters read (`chapter_read`), grouped the same way.
/// Returns the page's entries, how many there are in all, and how many
/// watches have no date, all of them within `find`.
pub async fn diary(
    pool: &SqlitePool,
    user_id: i64,
    find: &Find,
    limit: i64,
    offset: i64,
) -> AppResult<(Vec<Value>, i64, i64)> {
    let groups: Vec<DiaryGroupRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT * FROM (
            SELECT substr(w.watched_at, 1, 10) AS day,
                   MAX(w.watched_at) AS latest,
                   t.kind, t.id, t.name, t.poster_path,
                   COUNT(*),
                   MAX(w.is_rewatch),
                   MAX(w.source = 'import'),
                   w.episode_id IS NULL AS film,
                   l.rating
              FROM watch_event w
              JOIN title t ON t.id = w.title_id
              -- Only what is in the library: a title taken out leaves the diary.
              JOIN library_entry l ON l.title_id = t.id AND l.user_id = ?1
             WHERE w.user_id = ?1 AND w.undated = 0 AND {FOUND}
             GROUP BY day, t.id, film
            UNION ALL
            SELECT substr(r.read_at, 1, 10) AS day,
                   MAX(r.read_at) AS latest,
                   t.kind, t.id, t.name, t.poster_path,
                   SUM(r.span), 0, MAX(r.source = 'import'), 0, l.rating
              FROM (SELECT user_id, title_id, read_at, span, source FROM chapter_read
                     WHERE user_id = ?1
                    UNION ALL
                    -- A volume ticked by hand: its chapters are not known.
                    SELECT user_id, title_id, read_at, 0, 'manual' FROM volume_read
                     WHERE user_id = ?1 AND read_at IS NOT NULL) r
              JOIN title t ON t.id = r.title_id
              JOIN library_entry l ON l.title_id = t.id AND l.user_id = r.user_id
             WHERE r.user_id = ?1 AND {FOUND}
             GROUP BY day, t.id)
          ORDER BY day DESC, latest DESC
          LIMIT ?4 OFFSET ?5"
    )))
    .bind(user_id)
    .bind(&find.words)
    .bind(find.title_id)
    .bind(limit)
    .bind(offset)
    .fetch_all(pool)
    .await?;

    let mut entries = Vec::with_capacity(groups.len());
    for (day, latest, kind, title_id, name, poster_path, count, rewatch, imported, film, rating) in
        groups
    {
        let manga = matches!(kind.as_str(), "manga" | "book" | "comic");
        let mut by_page = false;
        let chapters: Vec<(i64,)> = if kind == "book" {
            // A book's day is where it was taken up and where it was left.
            let (first, last, pages): (i64, i64, bool) =
                sqlx::query_as(sqlx::AssertSqlSafe(format!(
                    "SELECT MIN(r.chapter - r.span + 1), MAX(r.chapter), {}
                       FROM chapter_read r JOIN title t ON t.id = r.title_id
                      WHERE r.user_id = ? AND r.title_id = ? AND substr(r.read_at, 1, 10) = ?",
                    crate::catalog::BY_PAGE
                )))
                .bind(user_id)
                .bind(title_id)
                .bind(&day)
                .fetch_one(pool)
                .await?;
            by_page = pages;
            vec![(first,), (last,)]
        } else if manga {
            sqlx::query_as(
                "SELECT DISTINCT chapter FROM chapter_read
                  WHERE user_id = ? AND title_id = ? AND substr(read_at, 1, 10) = ?
                  ORDER BY chapter",
            )
            .bind(user_id)
            .bind(title_id)
            .bind(&day)
            .fetch_all(pool)
            .await?
        } else {
            Vec::new()
        };
        // The volumes that day's chapters finished, in the printing followed.
        let volumes: Vec<(i64, Option<String>)> = if kind == "manga" || kind == "comic" {
            sqlx::query_as(
                "SELECT DISTINCT v.volume AS volume, e.name
                   FROM chapter_read r
                   JOIN library_entry l ON l.title_id = r.title_id AND l.user_id = r.user_id
                   JOIN manga_volume v ON v.title_id = r.title_id AND v.edition = l.edition
                                      AND v.last = r.chapter
                   LEFT JOIN manga_edition e ON e.title_id = v.title_id AND e.edition = v.edition
                  WHERE r.user_id = ?1 AND r.title_id = ?2 AND substr(r.read_at, 1, 10) = ?3
                 UNION
                 SELECT v.volume, e.name
                   FROM volume_read v
                   LEFT JOIN manga_edition e ON e.title_id = v.title_id AND e.edition = v.edition
                  WHERE v.user_id = ?1 AND v.title_id = ?2 AND substr(v.read_at, 1, 10) = ?3
                  ORDER BY volume",
            )
            .bind(user_id)
            .bind(title_id)
            .bind(&day)
            .fetch_all(pool)
            .await?
        } else {
            Vec::new()
        };
        let episodes: Vec<DiaryEpisodeRow> = if film == 1 || manga {
            Vec::new()
        } else {
            sqlx::query_as(
                "SELECT e.season_number, e.episode_number, e.name, w.is_rewatch
                   FROM watch_event w
                   JOIN episode e ON e.id = w.episode_id
                  WHERE w.user_id = ?
                    AND w.title_id = ?
                    AND w.undated = 0
                    AND substr(w.watched_at, 1, 10) = ?
                  ORDER BY e.season_number, e.episode_number",
            )
            .bind(user_id)
            .bind(title_id)
            .bind(&day)
            .fetch_all(pool)
            .await?
        };

        let with = if manga {
            Vec::new()
        } else {
            let ids = crate::together::on_day(pool, user_id, title_id, &day, film == 1).await?;
            crate::together::names(pool, &ids).await?
        };
        entries.push(json!({
            "day": day,
            "with": with,
            "watched_at": latest,
            "id": title_id,
            "kind": kind,
            "title": name,
            "poster_path": poster_path,
            "film": film == 1,
            "count": count,
            "rewatch": rewatch == 1,
            "imported": imported == 1,
            "rating": if film == 1 || manga { rating } else { None },
            "by_page": by_page,
            "edition": volumes.first().and_then(|v| v.1.clone()),
            "volumes": volumes.into_iter().map(|v| v.0).collect::<Vec<_>>(),
            "chapters": chapters.into_iter().map(|c| c.0).collect::<Vec<_>>(),
            "episodes": episodes
                .into_iter()
                .map(|(s, e, ep_name, ep_rewatch)| json!({
                    "season_number": s,
                    "episode_number": e,
                    "name": ep_name,
                    "rewatch": ep_rewatch == 1,
                }))
                .collect::<Vec<_>>(),
        }));
    }

    let (total,): (i64,) = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT COUNT(*) FROM (
            SELECT 1 FROM watch_event w
             JOIN title t ON t.id = w.title_id
             JOIN library_entry l ON l.title_id = w.title_id AND l.user_id = w.user_id
             WHERE w.user_id = ?1 AND w.undated = 0 AND {FOUND}
             GROUP BY substr(w.watched_at, 1, 10), w.title_id, w.episode_id IS NULL
            UNION ALL
            SELECT 1 FROM (SELECT title_id, read_at FROM chapter_read WHERE user_id = ?1
                           UNION ALL
                           SELECT title_id, read_at FROM volume_read
                            WHERE user_id = ?1 AND read_at IS NOT NULL) r
             JOIN title t ON t.id = r.title_id
             -- As listed above, or the count never meets the entries.
             JOIN library_entry l ON l.title_id = r.title_id AND l.user_id = ?1
             WHERE {FOUND}
             GROUP BY substr(r.read_at, 1, 10), r.title_id)"
    )))
    .bind(user_id)
    .bind(&find.words)
    .bind(find.title_id)
    .fetch_one(pool)
    .await?;

    let (undated,): (i64,) = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT COUNT(*) FROM watch_event w
               JOIN title t ON t.id = w.title_id
               JOIN library_entry l ON l.title_id = w.title_id AND l.user_id = w.user_id
              WHERE w.user_id = ?1 AND w.undated = 1 AND {FOUND}"
    )))
    .bind(user_id)
    .bind(&find.words)
    .bind(find.title_id)
    .fetch_one(pool)
    .await?;

    Ok((entries, total, undated))
}

/// Move a day's group of watches to a different date, onto each episode's
/// release date, or out of the diary altogether. This is how a catch-up that
/// was logged as "today" gets put right after the fact.
/// Says how many watches and reads moved.
pub async fn redate(
    pool: &SqlitePool,
    user_id: i64,
    title_id: i64,
    day: &str,
    when: &crate::bulk::When,
    date: Option<&str>,
) -> AppResult<u64> {
    use crate::bulk::{evening_of, When};

    // Numbered parameters, because each branch binds a different number of
    // them: ?1 title, ?2 day, ?3 the account, ?4 a timestamp where one is used.
    let scope = "WHERE user_id = ?3 AND title_id = ?1 AND undated = 0
                   AND substr(watched_at, 1, 10) = ?2";

    let changed = match when {
        When::Unknown => {
            sqlx::query(sqlx::AssertSqlSafe(format!(
                "UPDATE watch_event SET undated = 1 {scope}"
            )))
            .bind(title_id)
            .bind(day)
            .bind(user_id)
            .execute(pool)
            .await?
        }
        When::Release => {
            // Episodes take their air date; a film takes its release date.
            sqlx::query(sqlx::AssertSqlSafe(format!(
                "UPDATE watch_event
                    SET watched_at = COALESCE(
                            (SELECT e.air_date || 'T20:00:00Z' FROM episode e
                              WHERE e.id = watch_event.episode_id),
                            (SELECT t.release_date || 'T20:00:00Z' FROM title t
                              WHERE t.id = watch_event.title_id AND watch_event.episode_id IS NULL),
                            watched_at),
                        undated = CASE WHEN COALESCE(
                            (SELECT e.air_date FROM episode e WHERE e.id = watch_event.episode_id),
                            (SELECT t.release_date FROM title t
                              WHERE t.id = watch_event.title_id AND watch_event.episode_id IS NULL)
                        ) IS NULL THEN 1 ELSE 0 END
                  {scope}"
            )))
            .bind(title_id)
            .bind(day)
            .bind(user_id)
            .execute(pool)
            .await?
        }
        When::Date => {
            let stamp = evening_of(date.unwrap_or(""))?;
            sqlx::query(sqlx::AssertSqlSafe(format!(
                "UPDATE watch_event SET watched_at = ?4 {scope}"
            )))
            .bind(title_id)
            .bind(day)
            .bind(user_id)
            .bind(stamp)
            .execute(pool)
            .await?
        }
        When::Today => {
            sqlx::query(sqlx::AssertSqlSafe(format!(
                "UPDATE watch_event SET watched_at = ?4 {scope}"
            )))
            .bind(title_id)
            .bind(day)
            .bind(user_id)
            .bind(chrono::Utc::now().stamp())
            .execute(pool)
            .await?
        }
    };

    // A manga's day of reading moves the same way. Chapters have no release
    // dates, so that choice leaves them where they are; a day not known takes
    // them out of the diary, and the count stays.
    let day_reads = "WHERE user_id = ?1 AND title_id = ?2 AND substr(read_at, 1, 10) = ?3";
    let (sql, stamp) = match when {
        When::Release => (None, None),
        When::Unknown => (Some(format!("DELETE FROM chapter_read {day_reads}")), None),
        When::Date => (
            Some(format!("UPDATE chapter_read SET read_at = ?4 {day_reads}")),
            Some(evening_of(date.unwrap_or(""))?),
        ),
        When::Today => (
            Some(format!("UPDATE chapter_read SET read_at = ?4 {day_reads}")),
            Some(chrono::Utc::now().stamp()),
        ),
    };
    let read = match sql {
        Some(sql) => {
            let mut q = sqlx::query(sqlx::AssertSqlSafe(sql))
                .bind(user_id)
                .bind(title_id)
                .bind(day);
            if let Some(stamp) = &stamp {
                q = q.bind(stamp);
            }
            let chapters = q.execute(pool).await?.rows_affected();
            // Volumes ticked by hand that day go with them; one whose day is
            // not known stays ticked.
            let volumes = sqlx::query(
                "UPDATE volume_read SET read_at = ?4
                  WHERE user_id = ?1 AND title_id = ?2 AND substr(read_at, 1, 10) = ?3",
            )
            .bind(user_id)
            .bind(title_id)
            .bind(day)
            .bind(&stamp)
            .execute(pool)
            .await?
            .rows_affected();
            chapters + volumes
        }
        None => 0,
    };

    Ok(changed.rows_affected() + read)
}

/// Which of a title's two days is being moved.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Edge {
    Started,
    Finished,
}

/// What moving one of a title's days does: the day whose watches go to `to`,
/// and which of the entry's days are written. A film or a show watched in one
/// day starts and finishes together, so moving either moves both. A start
/// after the finish, or a finish before the start, is refused.
pub fn moving_day(
    started: Option<&str>,
    finished: Option<&str>,
    edge: Edge,
    to: &str,
) -> crate::error::AppResult<(Option<String>, bool, bool)> {
    use crate::error::AppError;
    let together = started.is_some() && started == finished;
    if !together {
        match edge {
            Edge::Started if finished.is_some_and(|f| to > f) => {
                return Err(AppError::BadRequest(
                    "Started can't be after finished.".into(),
                ))
            }
            Edge::Finished if started.is_some_and(|s| to < s) => {
                return Err(AppError::BadRequest(
                    "Finished can't be before started.".into(),
                ))
            }
            _ => {}
        }
    }
    let from = match edge {
        Edge::Started => started,
        Edge::Finished => finished,
    };
    Ok((
        from.map(str::to_string),
        together || edge == Edge::Started,
        together || edge == Edge::Finished,
    ))
}

/// Move the day a title was started or finished, as its page's dates do:
/// that day's watches and reads go to the new day, and the entry keeps the
/// day as one it knows. Answers how many watches and reads moved.
pub async fn move_edge(
    pool: &SqlitePool,
    user_id: i64,
    title_id: i64,
    kind: &str,
    edge: Edge,
    to: &str,
) -> AppResult<u64> {
    use crate::bulk::When;
    use crate::error::AppError;
    crate::bulk::evening_of(to)?;
    let Some(history) = crate::store::history(pool, user_id, title_id, kind).await? else {
        return Err(AppError::BadRequest("Add it to your library first.".into()));
    };
    let (from, start, finish) = moving_day(
        history.started.as_deref(),
        history.finished.as_deref(),
        edge,
        to,
    )?;
    let moved = match from {
        Some(day) if day != to => {
            redate(pool, user_id, title_id, &day, &When::Date, Some(to)).await?
        }
        _ => 0,
    };
    sqlx::query(
        "UPDATE library_entry
            SET started_at = CASE WHEN ?1 THEN ?3 ELSE started_at END,
                finished_at = CASE WHEN ?2 THEN ?3 ELSE finished_at END
          WHERE user_id = ?4 AND title_id = ?5",
    )
    .bind(start)
    .bind(finish)
    .bind(to)
    .bind(user_id)
    .bind(title_id)
    .execute(pool)
    .await?;
    Ok(moved)
}

#[cfg(test)]
mod edge_tests {
    use super::{moving_day, Edge};

    #[test]
    fn a_film_seen_in_a_day_moves_both_days() {
        let (from, start, finish) = moving_day(
            Some("2026-07-29"),
            Some("2026-07-29"),
            Edge::Finished,
            "2026-08-02",
        )
        .unwrap();
        assert_eq!(from.as_deref(), Some("2026-07-29"));
        assert!(start && finish);
    }

    #[test]
    fn a_show_moves_only_the_day_asked_for() {
        let (from, start, finish) = moving_day(
            Some("2026-01-03"),
            Some("2026-02-10"),
            Edge::Started,
            "2026-01-01",
        )
        .unwrap();
        assert_eq!(from.as_deref(), Some("2026-01-03"));
        assert!(start && !finish);
    }

    #[test]
    fn the_days_never_cross() {
        assert!(moving_day(
            Some("2026-01-03"),
            Some("2026-02-10"),
            Edge::Started,
            "2026-03-01"
        )
        .is_err());
        assert!(moving_day(
            Some("2026-01-03"),
            Some("2026-02-10"),
            Edge::Finished,
            "2025-12-31"
        )
        .is_err());
    }
}
