//! The Comics tab: Metron's series, and the graphic novels Metron lacks.
//!
//! Metron lists comics by the series and has no Fun Home, Ghost World,
//! Asterix, Tintin or Calvin and Hobbes. Hardcover files those as graphic
//! novels, so a name Metron answered with nothing of that name is answered
//! by Hardcover's (`forms::graphic_novel`): one card per book, kind
//! `comic`, never in Books. A name Metron does have stays Metron's alone,
//! or Saga would list its twelve collected volumes beside itself.

use serde_json::{json, Value};

use crate::anilist::theirs::{self, Work};
use crate::error::AppResult;
use crate::hardcover;
use crate::metron;
use crate::ranking;
use crate::sift;
use crate::state::AppState;
use crate::text::Closeness;
use crate::tmdb::models::SearchItem;

/// How long a comics search waits for Hardcover before it is answered
/// "still loading" and asked again.
const WAIT: std::time::Duration = std::time::Duration::from_millis(1500);

/// The most series one name asks Hardcover about.
const SERIES_MOST: usize = 4;

/// The most graphic novels one name lists.
const MOST: usize = 24;

/// Readers under which a graphic novel beside a well-read one is a stray
/// record ("They Explored the Moon", one reader, beside Tintin in Tibet).
const STRAY: f64 = 10.0;

/// Comics for a search and whether a source is still being asked.
pub async fn search(
    state: &AppState,
    user_id: i64,
    term: &str,
    kept_only: bool,
) -> (Vec<SearchItem>, bool) {
    let (mut found, pending) = metron::search_listed(state, user_id, term, kept_only).await;
    if !without_metrons_manga(state, &mut found, kept_only).await {
        return (found, true);
    }
    if pending || !hardcover::enabled(state) || found.iter().any(|c| answers(c, term)) {
        return (found, pending);
    }
    // Only when Metron said so: one that failed has not said it lacks it.
    if !matches!(metron::search(state, term, true).await, Ok(Some(_))) {
        return (found, false);
    }
    let asked = tokio::time::timeout(WAIT, hardcover::drawn(state, term, kept_only)).await;
    let docs = match asked {
        Ok(Ok(Some(docs))) => docs,
        Ok(Ok(None)) | Err(_) => return (found, true),
        Ok(Err(e)) => {
            tracing::info!(error = %e, "graphic novels not read");
            return (found, false);
        }
    };
    let novels = match from_hardcover(state, term, &docs, kept_only).await {
        Ok(Some(novels)) => novels,
        Ok(None) => return (found, true),
        Err(e) => {
            tracing::info!(error = %e, "comic series not read");
            return (found, false);
        }
    };
    // Metron's loose answers go: they only share a word with the name.
    if novels.is_empty() {
        return (found, false);
    }
    let mut novels = novels;
    if !without_manga(state, &mut novels, kept_only).await {
        return (found, true);
    }
    if let Err(e) = crate::routes::search::annotate_library(state, user_id, &mut novels).await {
        tracing::warn!(error = %e, "graphic novels not marked with the library");
    }
    ranking::mark(&mut novels, term);
    metron::shape::ranked(&mut novels);
    novels.truncate(MOST);
    (novels, false)
}

/// The most comics the Comics tab opens with.
const POPULAR: usize = 60;

/// Years a comic's first issue may come before the book Hardcover counts
/// its readers by, for the two to be the same comic: *The Sandman* began in
/// 1989 and its first volume is dated 1991.
const COLLECTED_WITHIN: i32 = 30;

/// Where the finished list is kept, a week.
const POPULAR_KEY: &str = "comics-popular:2";

/// Comics before anything is typed, from what the worker prepared; put
/// together now only when it has not come to it yet.
pub async fn popular(state: &AppState) -> AppResult<Vec<SearchItem>> {
    if !hardcover::enabled(state) {
        return Ok(Vec::new());
    }
    if let Some(list) = hardcover::kept(state, POPULAR_KEY).await? {
        if let Ok(list) = serde_json::from_value(list) {
            return Ok(list);
        }
    }
    prepare(state).await
}

/// The most read comics, by Hardcover's readers, each as Metron's series
/// where Metron has it and as Hardcover's own where it does not. Metron
/// counts no readers, so a list of its own would be the newest or the
/// longest. Kept for `popular`; the worker does it again every hour.
pub async fn prepare(state: &AppState) -> AppResult<Vec<SearchItem>> {
    let docs = hardcover::most_read_drawn(state).await?;
    // One for each comic, by its series' name, in the order they are read.
    let mut seen: Vec<String> = Vec::new();
    let mut found: Vec<(Option<SearchItem>, Option<i64>, SearchItem)> = Vec::new();
    for item in hardcover::graphic_novels(&docs) {
        let doc = docs
            .iter()
            .find(|d| hardcover::doc_id(d) == item.hardcover_id);
        let series = doc.and_then(hardcover::volume_in);
        let name = match series {
            Some(_) => {
                hardcover::without_printing(item.series.first().map_or("", |s| &s.name)).to_string()
            }
            None => item.name.clone(),
        };
        let words = crate::text::words(&name).join(" ");
        if words.is_empty() || seen.contains(&words) || found.len() >= POPULAR {
            continue;
        }
        seen.push(words);
        let metrons = metron::index::exactly(&state.pool, &name)
            .await?
            .and_then(|data| metron::shape::listed(&data, "").into_iter().next())
            .filter(|m| same_comic(m, &item))
            .map(|mut m| {
                m.poster_path = m.poster_path.or_else(|| item.poster_path.clone());
                m
            });
        found.push((metrons, series, item));
    }
    let asked: Vec<i64> = found
        .iter()
        .filter(|(metrons, ..)| metrons.is_none())
        .filter_map(|(_, series, _)| *series)
        .collect();
    let mut whole: Vec<SearchItem> = Vec::new();
    // A few at a time: each series comes with every one of its volumes.
    for some in asked.chunks(SERIES_MOST) {
        let series = hardcover::comic_series(state, some, false).await?;
        whole.extend(series.iter().flatten().filter_map(hardcover::comic_card));
    }
    let mut list: Vec<SearchItem> = found
        .into_iter()
        .filter_map(|(metrons, series, item)| match (metrons, series) {
            (Some(metrons), _) => Some(metrons),
            (None, Some(id)) => whole
                .iter()
                .find(|w| w.hardcover_series_id == Some(id))
                .cloned(),
            (None, None) => Some(item),
        })
        .collect();
    without_metrons_manga(state, &mut list, false).await;
    without_manga(state, &mut list, false).await;
    if !list.is_empty() {
        hardcover::keep(state, POPULAR_KEY, &json!(list)).await?;
    }
    Ok(list)
}

/// Leaves out the comics of Hardcover's that are a manga of AniList's
/// (`theirs`), which Manga lists. One AniList has not been asked about, or
/// could not say of, goes as well: a double is worse than a wait. False when
/// one did, so the page asks again.
async fn without_manga(state: &AppState, comics: &mut Vec<SearchItem>, kept_only: bool) -> bool {
    let of_hardcover = |c: &SearchItem| c.hardcover_id.is_some() || c.hardcover_series_id.is_some();
    let works: Vec<Work> = comics
        .iter()
        .filter(|c| of_hardcover(c))
        .map(|c| Work {
            name: c.name.clone(),
            makers: c.authors.clone(),
            drawn: true,
        })
        .collect();
    let found = said(state, &works, kept_only).await;
    let mut verdicts = found.iter();
    comics.retain(|c| !of_hardcover(c) || matches!(verdicts.next(), Some(Some(None))));
    found.iter().all(Option::is_some)
}

/// The same for Metron's, which names no maker in a list: only one of a
/// manga's own name (*Lone Wolf and Cub*) is read for who made it, since
/// Marvel's *Emma* is no manga. One Metron cannot say of stays.
async fn without_metrons_manga(
    state: &AppState,
    comics: &mut Vec<SearchItem>,
    kept_only: bool,
) -> bool {
    let names: Vec<String> = comics
        .iter()
        .filter(|c| c.metron_id.is_some())
        .map(|c| c.name.to_lowercase())
        .collect();
    let manga = match crate::catalog::manga_names_among(&state.pool, &names).await {
        Ok(manga) => manga,
        Err(e) => {
            tracing::warn!(error = %e, "manga names not read");
            return true;
        }
    };
    let mut works: Vec<(i64, Work)> = Vec::new();
    let mut waiting: Vec<i64> = Vec::new();
    for c in comics.iter() {
        let Some(id) = c.metron_id else { continue };
        if !manga.contains(&c.name.to_lowercase()) {
            continue;
        }
        match metron::makers(state, id, kept_only).await {
            Ok(Some(makers)) => works.push((
                id,
                Work {
                    name: c.name.clone(),
                    makers,
                    drawn: true,
                },
            )),
            Ok(None) => waiting.push(id),
            Err(e) => tracing::info!(id, error = %e, "who made a comic not read"),
        }
    }
    let asked: Vec<Work> = works.iter().map(|(_, w)| w.clone()).collect();
    for ((id, _), theirs) in works.iter().zip(said(state, &asked, kept_only).await) {
        match theirs {
            Some(Some(_)) => comics.retain(|c| c.metron_id != Some(*id)),
            Some(None) => {}
            None => waiting.push(*id),
        }
    }
    comics.retain(|c| !c.metron_id.is_some_and(|id| waiting.contains(&id)));
    waiting.is_empty()
}

/// What AniList says of each work, `None` where it has not.
async fn said(
    state: &AppState,
    works: &[Work],
    kept_only: bool,
) -> Vec<Option<Option<theirs::Theirs>>> {
    match theirs::find(state, works, kept_only, true).await {
        Ok(found) => found,
        Err(e) => {
            tracing::info!(error = %e, "comics not checked with AniList");
            vec![None; works.len()]
        }
    }
}

/// Whether Metron's series is the comic a book of Hardcover's collects: of
/// its name, begun no later than the book and not a lifetime before it.
fn same_comic(metrons: &SearchItem, book: &SearchItem) -> bool {
    match (metrons.year, book.year) {
        (Some(began), Some(out)) => (out - COLLECTED_WITHIN..=out + 1).contains(&began),
        _ => false,
    }
}

/// The comics Hardcover has for a name: a book on its own as itself, one
/// volume of a series as that series, and only when Hardcover holds the
/// whole of it (`hardcover::whole_series`). `None` while a series is not
/// kept and `kept_only` says not to ask.
async fn from_hardcover(
    state: &AppState,
    term: &str,
    docs: &[Value],
    kept_only: bool,
) -> AppResult<Option<Vec<SearchItem>>> {
    let mut novels = hardcover::graphic_novels(docs);
    sift::books_close(&mut novels, term);
    // By its own name or its series': Hardcover also answers on what a
    // record says of itself ("the giver" brought Give and Take).
    novels.retain(|n| {
        answers(n, term)
            || n.series
                .iter()
                .any(|s| ranking::names(&s.name, term) <= Closeness::AllWords)
    });
    without_strays(&mut novels);
    if a_manga(docs, term, &novels) {
        return Ok(Some(Vec::new()));
    }
    novels.sort_by(|a, b| readers(b).total_cmp(&readers(a)));
    let series_of = |item: &SearchItem| {
        docs.iter()
            .find(|d| hardcover::doc_id(d) == item.hardcover_id)
            .and_then(hardcover::volume_in)
    };
    let mut ids: Vec<i64> = Vec::new();
    for id in novels.iter().filter_map(series_of) {
        if !ids.contains(&id) && ids.len() < SERIES_MOST {
            ids.push(id);
        }
    }
    let Some(series) = hardcover::comic_series(state, &ids, kept_only).await? else {
        return Ok(None);
    };
    let mut out: Vec<SearchItem> = series.iter().filter_map(hardcover::comic_card).collect();
    out.extend(novels.into_iter().filter(|n| series_of(n).is_none()));
    // Another printing of one already listed is no second comic.
    let listed = out.clone();
    crate::quality::books_without_printings(&mut out, &listed, term);
    Ok(Some(out))
}

/// Whether a name is a manga's, whose volumes are AniList's to list: among
/// what Hardcover drew under it, manga are read more than comics.
fn a_manga(docs: &[Value], term: &str, novels: &[SearchItem]) -> bool {
    let manga = docs
        .iter()
        .filter(|d| hardcover::forms::is_manga(d))
        .filter(|d| {
            d["title"]
                .as_str()
                .is_some_and(|n| ranking::names(n, term) <= Closeness::AllWords)
        })
        .filter_map(|d| d["users_count"].as_f64())
        .fold(0.0, f64::max);
    manga > novels.iter().map(readers).fold(0.0, f64::max)
}

/// A comic's issues for its page, or the volumes of one Hardcover keeps:
/// `{ issues, volumes, pending }`.
pub async fn page_issues(state: &AppState, title_id: i64) -> AppResult<Value> {
    let external = crate::catalog::externals(&state.pool, title_id).await?;
    let Some(series) = external.hardcover_series.first().copied() else {
        return metron::page_issues(state, title_id).await;
    };
    let asked = tokio::time::timeout(WAIT, hardcover::comic_series(state, &[series], false)).await;
    let issues = match asked {
        Ok(Ok(found)) => found
            .and_then(|s| s.first().map(hardcover::comic_volumes))
            .unwrap_or_default(),
        Ok(Err(e)) => {
            tracing::info!(title_id, error = %e, "a comic's volumes not read");
            Vec::new()
        }
        Err(_) => return Ok(json!({ "issues": [], "volumes": true, "pending": true })),
    };
    Ok(json!({ "issues": issues, "volumes": true, "pending": false }))
}

fn readers(item: &SearchItem) -> f64 {
    item.popularity.unwrap_or(0.0)
}

/// Whether a comic is one the words name.
fn answers(comic: &SearchItem, term: &str) -> bool {
    ranking::names(&comic.name, term) <= Closeness::AllWords
}

fn without_strays(novels: &mut Vec<SearchItem>) {
    let best = novels.iter().map(readers).fold(0.0, f64::max);
    if best >= STRAY * 5.0 {
        novels.retain(|c| c.in_library.is_some() || readers(c) >= STRAY);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn comic(name: &str, readers: f64) -> SearchItem {
        SearchItem {
            kind: "comic".into(),
            name: name.into(),
            popularity: Some(readers),
            ..SearchItem::default()
        }
    }

    #[test]
    fn a_name_metron_has_is_metrons() {
        assert!(answers(&comic("Saga", 72.0), "saga"));
        assert!(answers(&comic("Maus: A Survivor's Tale", 2.0), "maus"));
        assert!(!answers(&comic("Ghost Rider", 80.0), "ghost world"));
    }

    #[test]
    fn a_stray_record_leaves_only_beside_a_well_read_one() {
        let mut tintin = vec![
            comic("Tintin in Tibet", 131.0),
            comic("They Explored the Moon", 1.0),
        ];
        without_strays(&mut tintin);
        assert_eq!(tintin.len(), 1);
        let mut quiet = vec![comic("A Quiet Comic", 3.0)];
        without_strays(&mut quiet);
        assert_eq!(quiet.len(), 1);
    }
}
