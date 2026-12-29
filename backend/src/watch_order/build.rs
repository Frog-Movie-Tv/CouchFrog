//! Working orders out in the background, and a title page's answer.
//!
//! A page never asks a provider. It reads what is kept; when nothing is, or
//! what is kept is past its time, the title is queued and the worker
//! (`work`) gathers, decides and keeps it, a couple of titles a run. The
//! page shows nothing in the meantime and asks again a little later.

use std::time::Duration as StdDuration;

use chrono::Utc;
use serde_json::{json, Value};

use super::decide::{self, apply_overrides, entry_refs, thread, RelatedWork};
use super::records::{self, Kept};
use super::{in_order, up_next, Entry, Franchise, Order, Shape};
use crate::catalog::{self, ExternalId};
use crate::error::AppResult;
use crate::state::AppState;

/// Titles worked out per run, and how long one may take before the next
/// gets its turn.
const PER_RUN: i64 = 2;
const MOST_TIME: StdDuration = StdDuration::from_secs(240);

/// Every ref a title is kept under: its TMDB key, and its AniList anime,
/// its own or the one the anime lists give it.
pub async fn refs_of(state: &AppState, title_id: i64) -> AppResult<Vec<String>> {
    let externals = catalog::externals(&state.pool, title_id).await?;
    let mut refs: Vec<String> = Vec::new();
    if let Some(t) = &externals.tmdb {
        refs.push(format!("tmdb:{}/{}", t.kind, t.id));
    }
    for id in &externals.anilist {
        refs.push(format!("anilist:{id}"));
    }
    if let Some(id) = crate::anilist::anilist_for_title(&state.pool, &externals).await? {
        let r = format!("anilist:{id}");
        if !refs.contains(&r) {
            refs.push(r);
        }
    }
    Ok(refs)
}

/// The worker's turn: queue orders past their time, then work out the
/// titles asked about longest ago. How many were worked out.
pub async fn work(state: &AppState) -> usize {
    let now = Utc::now();
    let mut due = match records::due(&state.pool, PER_RUN).await {
        Ok(due) => due,
        Err(e) => {
            tracing::warn!(error = %e, "watch orders not read");
            return 0;
        }
    };
    // Orders past their week only when nobody is waiting on a page.
    if due.is_empty() {
        if let Ok(stale) = records::stale(&state.pool, now, PER_RUN).await {
            for id in &stale {
                let _ = records::queue(&state.pool, *id, now).await;
            }
            due = stale;
        }
    }
    let mut done = 0;
    for title_id in due {
        match tokio::time::timeout(MOST_TIME, work_out(state, title_id)).await {
            Ok(Ok(())) => done += 1,
            Ok(Err(e)) => {
                tracing::info!(title_id, error = %e, "watch order not worked out");
                let _ = records::postpone(&state.pool, title_id, now).await;
            }
            Err(_) => {
                tracing::info!(title_id, "watch order took too long");
                let _ = records::postpone(&state.pool, title_id, now).await;
            }
        }
        // Asked again by the next visit if it failed; never stuck in front.
        let _ = records::done(&state.pool, title_id).await;
    }
    done
}

/// Work a title's order out in a task of its own, once at a time per title.
fn start(state: &AppState, title_id: i64) {
    let first = state
        .ordering
        .lock()
        .map(|mut set| set.insert(title_id))
        .unwrap_or(false);
    if !first {
        return;
    }
    let state = state.clone();
    tokio::spawn(async move {
        let now = Utc::now();
        match tokio::time::timeout(MOST_TIME, work_out(&state, title_id)).await {
            Ok(Ok(())) => {}
            Ok(Err(e)) => {
                tracing::info!(title_id, error = %e, "watch order not worked out");
                let _ = records::postpone(&state.pool, title_id, now).await;
            }
            Err(_) => {
                tracing::info!(title_id, "watch order took too long");
                let _ = records::postpone(&state.pool, title_id, now).await;
            }
        }
        // The worker need not do it again.
        let _ = records::done(&state.pool, title_id).await;
        if let Ok(mut set) = state.ordering.lock() {
            set.remove(&title_id);
        }
    });
}

fn running(state: &AppState, title_id: i64) -> bool {
    state
        .ordering
        .lock()
        .map(|set| set.contains(&title_id))
        .unwrap_or(false)
}

/// Gather, decide, fix by hand, keep.
pub async fn work_out(state: &AppState, title_id: i64) -> AppResult<()> {
    // A title already in an order is worked out from where that order began.
    let own = refs_of(state, title_id).await?;
    let title_id = match records::seed_of(&state.pool, &own).await? {
        Some(seed) if seed != title_id && catalog::get_title(&state.pool, seed).await.is_ok() => {
            seed
        }
        _ => title_id,
    };
    let gathered = super::gather::gather(state, title_id).await?;
    // Half an answer is not kept over a whole one: the next visit asks again.
    if gathered.shaky {
        return Err(crate::error::AppError::Unavailable(
            "a provider failed while the order was gathered".into(),
        ));
    }
    let outcome = decide::decide(&gathered);
    if outcome.capped {
        tracing::info!(
            title_id,
            "watch order: a walk reached its limit, worth a look"
        );
    }
    tracing::debug!(title_id, reason = ?outcome.reason, "watch order worked out");
    let seed_refs = refs_of(state, title_id).await?;
    let mut refs = seed_refs.clone();
    if let Some(f) = &outcome.franchise {
        for e in &f.entries {
            refs.extend(entry_refs(e));
        }
    }
    refs.sort();
    refs.dedup();
    let fixes = records::overrides(&state.pool, &refs).await?;
    let universe = outcome.universe.clone();
    let outcome = apply_overrides(outcome, &fixes);
    records::store(
        &state.pool,
        title_id,
        &seed_refs,
        &outcome,
        universe.as_deref(),
        Utc::now(),
    )
    .await
}

/// A title page's watch order, for one account: the order with each entry's
/// status, what is up next, the title's thread through a universe, and its
/// Related links. `pending` while the worker has it.
pub async fn for_page(state: &AppState, user_id: i64, title_id: i64) -> AppResult<Value> {
    let row = catalog::get_title(&state.pool, title_id).await?;
    // A manga or book is only ever a source.
    if matches!(row.kind.as_str(), "manga" | "book" | "comic") {
        return Ok(json!({ "pending": false, "franchise": null, "related": [] }));
    }
    let refs = refs_of(state, title_id).await?;
    let kept = records::find(&state.pool, &refs).await?;
    let now = Utc::now();
    // In an order, it is worked out with the order; else once on its own.
    let wanted = match &kept {
        None => true,
        Some(k) => (k.franchise.is_none() && k.related.is_none()) || k.is_stale(now),
    };
    let mut pending = false;
    let nothing = kept
        .as_ref()
        .is_none_or(|k| k.franchise.is_none() && k.related.is_none());
    if wanted && nothing {
        // Someone is looking at it and nothing is kept: worked out now, not
        // behind the worker's queue, where a week's checks of other orders
        // (each up to four minutes of Wikidata) kept it waiting.
        start(state, title_id);
        pending = true;
    } else if wanted {
        records::queue(&state.pool, title_id, now).await?;
    } else if records::is_queued(&state.pool, title_id).await? || running(state, title_id) {
        pending = kept.is_none();
    }
    let Kept {
        franchise, related, ..
    } = kept.unwrap_or(Kept {
        franchise: None,
        related: None,
        at: None,
    });
    let related = related_view(state, user_id, related.unwrap_or_default()).await?;
    let franchise = match franchise {
        Some(f) if f.is_franchise() => Some(view(state, user_id, title_id, &refs, f).await?),
        _ => None,
    };
    Ok(json!({ "pending": pending, "franchise": franchise, "related": related }))
}

async fn related_view(
    state: &AppState,
    user_id: i64,
    related: Vec<RelatedWork>,
) -> AppResult<Vec<Value>> {
    let wanted: Vec<(String, String)> = related
        .iter()
        .map(|r| ("tmdb".to_string(), format!("{}/{}", r.kind, r.tmdb_id)))
        .collect();
    let library = crate::store::library_ids(&state.pool, user_id, &wanted).await?;
    let mut out = Vec::new();
    for r in related {
        let id = catalog::find(&state.pool, &ExternalId::tmdb(&r.kind, r.tmdb_id)).await?;
        let key = format!("{}/{}", r.kind, r.tmdb_id);
        let status = library
            .iter()
            .find(|(p, k, _, _)| p == "tmdb" && *k == key)
            .map(|(_, _, _, s)| s.clone());
        let mut v = json!(r);
        v["id"] = json!(id);
        v["year"] = json!(r
            .date
            .as_deref()
            .and_then(|d| d.get(..4)?.parse::<i32>().ok()));
        v["in_library"] = json!(status);
        out.push(v);
    }
    Ok(out)
}

/// The account's word on each entry: its library status, and whether it is
/// watched. A season of a show kept as one is watched when every episode of
/// it that is out is.
async fn statuses(
    state: &AppState,
    user_id: i64,
    entries: &[Entry],
) -> AppResult<Vec<(Option<i64>, Option<String>, bool)>> {
    let wanted: Vec<(String, String)> = entries
        .iter()
        .flat_map(|e| {
            let tmdb = e.tmdb_key().map(|k| ("tmdb".to_string(), k));
            let anilist = e
                .anilist_id
                .map(|id| ("anilist".to_string(), id.to_string()));
            tmdb.into_iter().chain(anilist)
        })
        .collect();
    let library = crate::store::library_ids(&state.pool, user_id, &wanted).await?;
    let mut out = Vec::with_capacity(entries.len());
    for e in entries {
        let mine = library.iter().find(|(p, k, _, _)| {
            (p == "tmdb" && e.tmdb_key().as_deref() == Some(k.as_str()))
                || (p == "anilist" && e.anilist_id.map(|id| id.to_string()).as_deref() == Some(k))
        });
        let id = match mine {
            Some((_, _, id, _)) => Some(*id),
            None => match (&e.tmdb_id, e.anilist_id) {
                (Some(t), _) => catalog::find(&state.pool, &ExternalId::tmdb(&e.kind, *t)).await?,
                (None, Some(a)) => catalog::find(&state.pool, &ExternalId::AniList(a)).await?,
                _ => None,
            },
        };
        let status = mine.map(|(_, _, _, s)| s.clone());
        let mut watched = status.as_deref() == Some("completed");
        if let (Some((_, _, title_id, _)), Some(season), Some((from, to))) =
            (mine, e.season, e.episodes)
        {
            if !watched {
                let (out_now, seen) =
                    crate::store::range_progress(&state.pool, user_id, *title_id, season, from, to)
                        .await?;
                watched = out_now > 0 && seen >= out_now;
            }
        }
        out.push((id, status, watched));
    }
    Ok(out)
}

async fn view(
    state: &AppState,
    user_id: i64,
    title_id: i64,
    refs: &[String],
    f: Franchise,
) -> AppResult<Value> {
    let marks = statuses(state, user_id, &f.entries).await?;
    let watched: Vec<bool> = marks.iter().map(|m| m.2).collect();
    // The page is the title: every season of a show TMDB keeps as one is
    // "here"; else the AniList anime it is.
    let tmdb_refs: Vec<&String> = refs.iter().filter(|r| r.starts_with("tmdb:")).collect();
    let mut current: Vec<usize> = f
        .entries
        .iter()
        .enumerate()
        .filter(|(i, e)| {
            marks[*i].0 == Some(title_id) || entry_refs(e).iter().any(|r| tmdb_refs.contains(&r))
        })
        .map(|(i, _)| i)
        .collect();
    if current.is_empty() {
        current = f
            .entries
            .iter()
            .enumerate()
            .filter(|(_, e)| entry_refs(e).iter().any(|r| refs.contains(r)))
            .map(|(i, _)| i)
            .collect();
    }
    let release = in_order(&f.entries, Order::Release);
    let story = f
        .has_story_order()
        .then(|| in_order(&f.entries, Order::Story));
    let next_release = up_next(&f.entries, &release, &watched);
    let next_story = story
        .as_ref()
        .and_then(|s| up_next(&f.entries, s, &watched));
    // A TMDB show AniList splits into seasons is all one page: "you're here"
    // is the season you are on (the first not watched), else its last.
    let in_release = |i: &usize| release.iter().position(|r| r == i).unwrap_or(usize::MAX);
    current.sort_by_key(in_release);
    let here = current
        .iter()
        .copied()
        .find(|&i| f.entries[i].role.is_main() && !watched[i])
        .or_else(|| {
            current
                .iter()
                .copied()
                .rev()
                .find(|&i| f.entries[i].role.is_main())
        })
        .or_else(|| current.first().copied());
    let threaded = match (f.shape, here) {
        (Shape::Universe, Some(i)) => Some(thread(&f.entries, i)),
        _ => None,
    };
    // Numbers for the main line, in release order.
    let mut number = vec![None; f.entries.len()];
    let mut n = 0;
    for &i in &release {
        if f.entries[i].role.is_main() {
            n += 1;
            number[i] = Some(n);
        }
    }
    let mut source_material = Vec::new();
    for s in &f.source_material {
        let id = match (s.anilist_id, s.openlibrary_id) {
            (Some(a), _) => catalog::find(&state.pool, &ExternalId::AniList(a)).await?,
            (None, Some(o)) => catalog::find(&state.pool, &ExternalId::OpenLibrary(o)).await?,
            _ => None,
        };
        let mut v = json!(s);
        v["id"] = json!(id);
        source_material.push(v);
    }
    let entries: Vec<Value> = f
        .entries
        .iter()
        .enumerate()
        .map(|(i, e)| {
            json!({
                "kind": e.kind,
                "tmdb_id": e.tmdb_id,
                "anilist_id": e.anilist_id,
                "id": marks[i].0,
                "name": e.name,
                "poster_path": e.poster_path,
                "date": e.date,
                "year": e.year(),
                "form": e.form,
                "role": e.role,
                "number": number[i],
                "story": e.story,
                "note": e.note,
                "in_library": marks[i].1,
                "watched": marks[i].2,
                "current": here == Some(i),
                // Another part of the page's own title: drawn, never linked.
                "this_title": current.contains(&i),
            })
        })
        .collect();
    let mains = f.entries.iter().filter(|e| e.role.is_main()).count();
    let watched_mains = f
        .entries
        .iter()
        .zip(&watched)
        .filter(|(e, w)| e.role.is_main() && **w)
        .count();
    Ok(json!({
        "name": f.name,
        "shape": f.shape,
        "origin": f.origin,
        "entries": entries,
        "release": release,
        "story": story,
        "up_next": { "release": next_release, "story": next_story },
        "thread": threaded,
        "source_material": source_material,
        "mains": mains,
        "extras": f.entries.len() - mains,
        "watched_mains": watched_mains,
    }))
}
