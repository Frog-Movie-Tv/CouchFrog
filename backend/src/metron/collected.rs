//! A comic's trade paperbacks on Metron: a series of their own beside the
//! issues' ("Saga TPB (2012)" beside "Saga (2012)"), each naming the very
//! issues it reprints.

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sqlx::SqlitePool;

use super::{behind, enabled, issue, issues, kept, shape};
use crate::error::AppResult;
use crate::state::AppState;

/// The most paperbacks read for one comic, one call each: *The Walking
/// Dead* has 32.
const MOST: i64 = 60;

/// One paperback.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Collected {
    pub number: i64,
    pub cover: Option<String>,
    pub year: Option<i64>,
    /// Metron's ids of the issues in it, of whatever comic.
    pub issues: Vec<i64>,
}

/// The series of a comic's paperbacks: of its name, begun no earlier, the
/// nearest in time. From Metron's list as Frog keeps it, so a comic without
/// any costs no call. Whether they are this comic's is for their issues to
/// say: four series are called Hawkeye.
async fn series_for(pool: &SqlitePool, comic: i64) -> AppResult<Option<i64>> {
    let row: Option<(i64,)> = sqlx::query_as(
        "SELECT t.id FROM comic_series c
           JOIN comic_series t ON t.words = c.words AND t.id != c.id
          WHERE c.id = ?1 AND t.issues BETWEEN 1 AND ?2 AND t.year >= c.year
            AND json_extract(t.body, '$.series_type.name') = 'Trade Paperback' COLLATE NOCASE
          ORDER BY t.year, t.issues DESC LIMIT 1",
    )
    .bind(comic)
    .bind(MOST)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(|r| r.0))
}

/// A paperback from Metron's detail of it. Pure.
pub fn from_detail(detail: &Value) -> Option<Collected> {
    let year = |v: &Value| v.as_str()?.get(..4)?.parse().ok();
    Some(Collected {
        number: shape::whole_number(detail)?,
        cover: shape::image_path(detail["image"].as_str()),
        year: year(&detail["store_date"]).or_else(|| year(&detail["cover_date"])),
        issues: detail["reprints"]
            .as_array()?
            .iter()
            .filter_map(|i| i["id"].as_i64())
            .collect(),
    })
}

/// Every paperback of a series; `None` with `kept_only` while one is not
/// kept. Each is kept a month (`issue`), so a lookup cut short goes on where
/// it was.
async fn read(state: &AppState, series: i64, kept_only: bool) -> AppResult<Option<Vec<Collected>>> {
    let Some(list) = issues(state, series, kept_only).await? else {
        return Ok(None);
    };
    let mut out = Vec::new();
    for id in list.iter().filter_map(|i| i["id"].as_i64()) {
        let detail = if kept_only {
            match kept(state, &format!("issue:1:{id}")).await? {
                Some(detail) => detail,
                None => return Ok(None),
            }
        } else {
            issue(state, id).await?
        };
        out.extend(from_detail(&detail));
    }
    Ok(Some(out))
}

/// A comic's paperbacks (`comic` is its series on Metron), and whether they
/// are still being read, which takes a call each and so a minute the first
/// time. None when Metron fails: Hardcover's volumes stand without them.
pub async fn of(state: &AppState, title_id: i64, comic: i64) -> AppResult<(Vec<Collected>, bool)> {
    if !enabled(state) {
        return Ok((Vec::new(), false));
    }
    let Some(series) = series_for(&state.pool, comic).await? else {
        return Ok((Vec::new(), false));
    };
    if let Some(found) = read(state, series, true).await? {
        return Ok((found, false));
    }
    let owned = state.clone();
    let found = behind(title_id, "collected", async move {
        Ok(json!(read(&owned, series, false).await?))
    })
    .await;
    Ok(match found {
        Some(Ok(found)) => (serde_json::from_value(found).unwrap_or_default(), false),
        Some(Err(e)) => {
            tracing::info!(title_id, error = %e, "Metron's paperbacks not read");
            (Vec::new(), false)
        }
        None => (Vec::new(), true),
    })
}
