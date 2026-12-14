//! A show's other episode orders: TMDB's episode groups (a DVD order, a
//! production order, story arcs). Separate from a franchise's watch order:
//! these reorder one show's own episodes, which stay TMDB's episodes by their
//! TMDB numbers, so ticking one in another order ticks the same episode.

use chrono::Duration;
use serde_json::{json, Value};

use crate::error::{AppError, AppResult};
use crate::state::AppState;

/// TMDB's episode group types, as the page names them.
pub fn type_name(kind: i64) -> &'static str {
    match kind {
        1 => "Original air date",
        2 => "Absolute",
        3 => "DVD",
        4 => "Digital",
        5 => "Story arc",
        6 => "Production",
        7 => "TV",
        _ => "Other",
    }
}

/// How long the groups are kept: they rarely change.
const KEEP_HOURS: i64 = 24 * 7;

/// The show's episode groups, without their episodes.
pub async fn orders(state: &AppState, tv_id: i64) -> AppResult<Vec<Value>> {
    let raw = state
        .tmdb
        .get(
            &format!("/tv/{tv_id}/episode_groups"),
            &[],
            Duration::hours(KEEP_HOURS),
        )
        .await?;
    Ok(list(&raw))
}

/// TMDB's list as the page reads it. Empty groups are left out.
pub fn list(raw: &Value) -> Vec<Value> {
    raw["results"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|g| g["episode_count"].as_i64().unwrap_or(0) > 0)
        .filter_map(|g| {
            Some(json!({
                "id": g["id"].as_str()?,
                "name": g["name"].as_str()?,
                "kind": type_name(g["type"].as_i64().unwrap_or(0)),
                "parts": g["group_count"].as_i64(),
                "episodes": g["episode_count"].as_i64(),
            }))
        })
        .collect()
}

/// One group, its parts in order, each with its episodes by TMDB's numbers.
/// Only a group the show lists is read, so the address cannot ask TMDB for
/// anything else.
pub async fn order(state: &AppState, tv_id: i64, group: &str) -> AppResult<Value> {
    let known = orders(state, tv_id).await?;
    let Some(summary) = known.iter().find(|g| g["id"].as_str() == Some(group)) else {
        return Err(AppError::NotFound("no such order".into()));
    };
    let raw = state
        .tmdb
        .get(
            &format!("/tv/episode_group/{group}"),
            &[],
            Duration::hours(KEEP_HOURS),
        )
        .await?;
    let mut out = parts(&raw);
    out["id"] = summary["id"].clone();
    out["name"] = summary["name"].clone();
    out["kind"] = summary["kind"].clone();
    Ok(out)
}

/// TMDB's group as parts of episodes.
pub fn parts(raw: &Value) -> Value {
    let mut groups: Vec<&Value> = raw["groups"]
        .as_array()
        .map(|g| g.iter().collect())
        .unwrap_or_default();
    groups.sort_by_key(|g| g["order"].as_i64().unwrap_or(0));
    let parts: Vec<Value> = groups
        .into_iter()
        .map(|g| {
            let mut episodes: Vec<&Value> = g["episodes"]
                .as_array()
                .map(|e| e.iter().collect())
                .unwrap_or_default();
            episodes.sort_by_key(|e| e["order"].as_i64().unwrap_or(0));
            json!({
                "name": g["name"],
                "episodes": episodes.into_iter().filter_map(|e| Some(json!({
                    "season": e["season_number"].as_i64()?,
                    "episode": e["episode_number"].as_i64()?,
                    "name": e["name"],
                    "air_date": e["air_date"],
                    "still_path": e["still_path"],
                }))).collect::<Vec<_>>(),
            })
        })
        .collect();
    json!({ "parts": parts })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_group_is_read_in_its_own_order() {
        let raw = json!({ "groups": [
            { "name": "Disc 2", "order": 2, "episodes": [
                { "season_number": 1, "episode_number": 3, "order": 0 } ] },
            { "name": "Disc 1", "order": 1, "episodes": [
                { "season_number": 1, "episode_number": 2, "order": 1 },
                { "season_number": 1, "episode_number": 1, "order": 0 } ] },
        ]});
        let out = parts(&raw);
        assert_eq!(out["parts"][0]["name"], "Disc 1");
        assert_eq!(out["parts"][0]["episodes"][0]["episode"], 1);
        assert_eq!(out["parts"][1]["episodes"][0]["episode"], 3);
    }

    #[test]
    fn empty_groups_are_left_out_and_types_named() {
        let raw = json!({ "results": [
            { "id": "a1", "name": "DVD Order", "type": 3, "group_count": 4, "episode_count": 22 },
            { "id": "b2", "name": "Empty", "type": 6, "group_count": 0, "episode_count": 0 },
        ]});
        let l = list(&raw);
        assert_eq!(l.len(), 1);
        assert_eq!(l[0]["kind"], "DVD");
    }
}
