//! The two copies of a library an account can take away: a complete JSON
//! backup that Frog can read back (`frog-library`), and a flat CSV for
//! anything that reads spreadsheets. Both formats are a contract with files
//! people already hold, so change them only by adding.
//!
//! Version 2 of the backup adds each title's Frog id and every provider id it
//! is known by (`ids`). Every version 1 field is still there; `tmdb_id` is
//! null for an anime TMDB lacks. A Frog id is only ever a label: an import,
//! here or on another Frog, goes by provider ids and names, never by it.

use crate::clock::Stamp;
use chrono::Utc;
use serde_json::{json, Value};
use std::collections::HashMap;

use crate::catalog::{self, ExternalId, Externals};
use crate::error::AppResult;
use crate::state::AppState;
use crate::store;

/// (title id, kind, TMDB id as `title_external` holds it, name, release
///  date, status, rating, favourite, notes, added, watches)
type ExportRow = (
    i64,
    String,
    Option<String>,
    String,
    Option<String>,
    String,
    Option<f64>,
    bool,
    Option<String>,
    String,
    i64,
);

/// (title, season, episode, my notes, watch count, latest dated watch)
type EpisodeExportRow = (i64, i64, i64, Option<String>, i64, Option<String>);

/// (title, watched_at, is_rewatch, source)
type WatchExportRow = (i64, String, i64, String);

/// (title, started, finished, rewatches, counted progress)
type KeptRow = (i64, Option<String>, Option<String>, i64, Option<i64>);

/// (title, season, episode, watched_at, who with)
type TogetherRow = (i64, Option<i64>, Option<i64>, String, String);

/// Rows of a whole library under the title each belongs to, in the order
/// they came.
fn by_title<T>(rows: Vec<T>, title: impl Fn(&T) -> i64) -> HashMap<i64, Vec<T>> {
    let mut out: HashMap<i64, Vec<T>> = HashMap::new();
    for row in rows {
        out.entry(title(&row)).or_default().push(row);
    }
    out
}

async fn export_rows(state: &AppState, user_id: i64) -> AppResult<Vec<ExportRow>> {
    Ok(sqlx::query_as(
        "SELECT t.id, t.kind, x.external_id, t.name, t.release_date, l.status, l.rating,
                l.favourite, l.notes, l.added_at,
                (SELECT COUNT(*) FROM watch_event w
                  WHERE w.user_id = ?1 AND w.title_id = t.id)
           FROM library_entry l JOIN title t ON t.id = l.title_id
           LEFT JOIN title_external x
                  ON x.title_id = t.id AND x.provider = 'tmdb' AND x.is_primary = 1
          WHERE l.user_id = ?1
          ORDER BY t.name COLLATE NOCASE",
    )
    .bind(user_id)
    .fetch_all(&state.pool)
    .await?)
}

/// The number in a TMDB id as `title_external` holds it.
fn tmdb_id_of(key: Option<&str>) -> Option<i64> {
    key.and_then(|k| ExternalId::parse("tmdb", k))
        .and_then(|x| x.tmdb_id())
}

/// A complete backup: everything needed to rebuild the library elsewhere.
pub async fn library_json(state: &AppState, user_id: i64) -> AppResult<Value> {
    let rows = export_rows(state, user_id).await?;

    // Each kind of record for the whole library at once, then handed out title
    // by title: asked for one title at a time, ten thousand of them took more
    // than the minute a browser waits.
    let pool = &state.pool;
    let episodes = async {
        let rows: Vec<EpisodeExportRow> = sqlx::query_as(
            "SELECT e.title_id, e.season_number, e.episode_number, s.notes, COUNT(w.id),
                    MAX(CASE WHEN w.undated = 0 THEN w.watched_at END)
               FROM library_entry l
               JOIN episode e ON e.title_id = l.title_id
               LEFT JOIN episode_state s ON s.episode_id = e.id AND s.user_id = ?1
               LEFT JOIN watch_event w ON w.user_id = ?1 AND w.episode_id = e.id
              WHERE l.user_id = ?1
              GROUP BY e.id
             HAVING s.notes IS NOT NULL OR COUNT(w.id) > 0
              ORDER BY e.title_id, e.season_number, e.episode_number",
        )
        .bind(user_id)
        .fetch_all(pool)
        .await?;
        AppResult::Ok(by_title(rows, |r| r.0))
    };
    let watches = async {
        let rows: Vec<WatchExportRow> = sqlx::query_as(
            "SELECT w.title_id, w.watched_at, w.is_rewatch, w.source
               FROM watch_event w
              WHERE w.user_id = ? AND w.episode_id IS NULL
              ORDER BY w.title_id, w.watched_at, w.id",
        )
        .bind(user_id)
        .fetch_all(pool)
        .await?;
        AppResult::Ok(by_title(rows, |r| r.0))
    };
    let kept = async {
        let rows: Vec<KeptRow> = sqlx::query_as(
            "SELECT title_id, started_at, finished_at, rewatch_count, progress
               FROM library_entry WHERE user_id = ?",
        )
        .bind(user_id)
        .fetch_all(pool)
        .await?;
        let rows: HashMap<i64, KeptRow> = rows.into_iter().map(|r| (r.0, r)).collect();
        AppResult::Ok(rows)
    };
    // Who each watch was with, by username: ids mean nothing on another Frog.
    let together = async {
        let rows: Vec<TogetherRow> = sqlx::query_as(
            "SELECT w.title_id, e.season_number, e.episode_number, w.watched_at, u.username
               FROM watch_with x
               JOIN watch_event w ON w.id = x.watch_event_id
               JOIN app_user u ON u.id = x.with_user_id
               LEFT JOIN episode e ON e.id = w.episode_id
              WHERE x.user_id = ?1 AND w.user_id = ?1
              ORDER BY w.title_id, w.watched_at, w.id, u.id",
        )
        .bind(user_id)
        .fetch_all(pool)
        .await?;
        AppResult::Ok(by_title(rows, |r| r.0))
    };
    let (mut ids, mut episodes, mut watches, mut kept, mut together, mut reads, mut volumes) = tokio::try_join!(
        catalog::library_externals(pool, user_id),
        episodes,
        watches,
        kept,
        together,
        store::library_reads(pool, user_id),
        store::library_volumes(pool, user_id),
    )?;

    let mut titles = Vec::with_capacity(rows.len());
    for (title_id, kind, tmdb, name, release_date, status, rating, favourite, notes, added_at, _) in
        rows
    {
        let ids: Externals = ids.remove(&title_id).unwrap_or_default();
        let episodes = episodes.remove(&title_id).unwrap_or_default();
        let watches = watches.remove(&title_id).unwrap_or_default();
        let together = together.remove(&title_id).unwrap_or_default();
        let reads = reads
            .remove(&title_id)
            .filter(|_| matches!(kind.as_str(), "manga" | "book" | "comic"))
            .unwrap_or_default();
        let volumes = volumes
            .remove(&title_id)
            .filter(|_| matches!(kind.as_str(), "manga" | "comic"))
            .unwrap_or_default();
        // Taken out of the library while this was read: it is not in it.
        let Some((_, started_at, finished_at, rewatch_count, progress)) = kept.remove(&title_id)
        else {
            continue;
        };

        let mut title = json!({
            "id": title_id,
            "ids": {
                "tmdb": ids.tmdb,
                "anilist": ids.anilist,
                "imdb": ids.imdb,
            },
            "kind": kind,
            "tmdb_id": tmdb_id_of(tmdb.as_deref()),
            "name": name,
            "release_date": release_date,
            "status": status,
            "rating": rating,
            "favourite": favourite,
            "notes": notes,
            "added_at": added_at,
            "started_at": started_at,
            "finished_at": finished_at,
            "rewatch_count": rewatch_count,
            // How far into a title followed as a count: a manga's chapters.
            "progress": progress,
            "episodes": episodes
                .into_iter()
                .map(|(_, s, e, notes, watched, watched_at)| json!({
                    "season": s, "episode": e, "rating": Value::Null,
                    "notes": notes, "watched": watched > 0, "watched_at": watched_at,
                }))
                .collect::<Vec<_>>(),
            "watches": watches
                .into_iter()
                .map(|(_, at, rewatch, source)| json!({
                    "watched_at": at, "rewatch": rewatch == 1, "source": source,
                }))
                .collect::<Vec<_>>(),
            // A manga's chapters, each on the day it was read.
            "reads": reads,
            // The volumes ticked by hand, each of its printing.
            "volumes": volumes,
            // Who watches were with, where anyone was named.
            "watched_with": together
                .into_iter()
                .map(|(_, season, episode, at, username)| json!({
                    "season": season, "episode": episode, "watched_at": at, "with": username,
                }))
                .collect::<Vec<_>>(),
        });
        // A book's only id; films and shows keep the shape they always had.
        if !ids.openlibrary.is_empty() {
            title["ids"]["openlibrary"] = json!(ids.openlibrary);
        }
        titles.push(title);
    }

    let settings: Option<(String,)> =
        sqlx::query_as("SELECT value FROM app_setting WHERE user_id = ? AND key = 'preferences'")
            .bind(user_id)
            .fetch_optional(&state.pool)
            .await?;

    Ok(json!({
        "format": "frog-library",
        "version": 2,
        "exported_at": Utc::now().stamp(),
        "app_version": env!("CARGO_PKG_VERSION"),
        "settings": settings
            .and_then(|(v,)| serde_json::from_str::<Value>(&v).ok())
            .unwrap_or_else(|| json!({})),
        "titles": titles,
        // What an administrator gave this account, by name: the pictures stay
        // with the instance.
        "badges": crate::badges::for_export(&state.pool, user_id)
            .await?
            .into_iter()
            .map(|(name, awarded_at)| json!({ "name": name, "awarded_at": awarded_at }))
            .collect::<Vec<_>>(),
    }))
}

/// A flat sheet, one row per title. Frog's and AniList's ids came later, so
/// they come last.
pub async fn library_csv(state: &AppState, user_id: i64) -> AppResult<String> {
    let rows = export_rows(state, user_id).await?;
    let ids = catalog::library_externals(&state.pool, user_id).await?;

    let mut out = String::from(concat!(
        "Type,TMDB ID,Title,Year,Status,Rating,Favourite,Added,Watches,",
        env!("BRAND_NAME"),
        " ID,AniList ID\n"
    ));
    for (
        title_id,
        kind,
        tmdb,
        name,
        release_date,
        status,
        rating,
        favourite,
        _,
        added_at,
        watches,
    ) in rows
    {
        let anilist = ids.get(&title_id).and_then(|x| x.anilist.first());
        let year = release_date.unwrap_or_default();
        let year = year.get(0..4).unwrap_or("");
        out.push_str(&format!(
            "{},{},{},{},{},{},{},{},{},{},{}\n",
            match kind.as_str() {
                "tv" => "Show",
                "manga" => "Manga",
                "book" => "Book",
                "comic" => "Comic",
                _ => "Film",
            },
            tmdb_id_of(tmdb.as_deref())
                .map(|id| id.to_string())
                .unwrap_or_default(),
            csv_field(&name),
            year,
            status,
            rating.map(|r| format!("{r:.0}")).unwrap_or_default(),
            if favourite { "yes" } else { "no" },
            added_at.get(0..10).unwrap_or(""),
            watches,
            title_id,
            anilist.map(|id| id.to_string()).unwrap_or_default(),
        ));
    }
    Ok(out)
}

/// Quote anything that would otherwise break a cell.
fn csv_field(value: &str) -> String {
    if value.contains([',', '"', '\n']) {
        format!("\"{}\"", value.replace('"', "\"\""))
    } else {
        value.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn csv_quotes_only_what_needs_it() {
        assert_eq!(csv_field("Heat"), "Heat");
        assert_eq!(
            csv_field("Crouching Tiger, Hidden Dragon"),
            "\"Crouching Tiger, Hidden Dragon\""
        );
        assert_eq!(csv_field("He said \"hi\""), "\"He said \"\"hi\"\"\"");
    }

    #[test]
    fn only_a_well_formed_tmdb_id_reads_as_one() {
        assert_eq!(tmdb_id_of(Some("tv/1399")), Some(1399));
        assert_eq!(tmdb_id_of(Some("1399")), None);
        assert_eq!(tmdb_id_of(None), None);
    }
}
