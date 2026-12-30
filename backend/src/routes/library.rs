use crate::clock::Stamp;
use axum::extract::{Path, Query, State};
use axum::Json;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::auth::Auth;
use crate::bulk::{self, Marking};
use crate::catalog;
use crate::error::{AppError, AppResult};
use crate::release;
use crate::state::AppState;
use crate::store::{self, EntryRecord, LibraryFilter, LibraryPatch, Page};

/// Room to send a whole library back: ten thousand entries with long notes.
pub const BULK_MAX_BYTES: usize = 32 * 1024 * 1024;

#[derive(Debug, Deserialize)]
pub struct ListQuery {
    pub status: Option<String>,
    /// watch | read: films and shows, or manga and books.
    pub shelf: Option<String>,
    pub kind: Option<String>,
    pub genre: Option<String>,
    pub q: Option<String>,
    pub favourite: Option<bool>,
    pub rewatched: Option<bool>,
    /// added | updated | name | rating | release | last_watched
    pub sort: Option<String>,
    /// asc | desc
    pub order: Option<String>,
    pub limit: Option<i64>,
    pub offset: Option<i64>,
}

/// More titles than any library holds: the page reads them all at once.
const MOST_TITLES: i64 = 50_000;

pub async fn list(
    auth: Auth,
    State(state): State<AppState>,
    Query(q): Query<ListQuery>,
) -> AppResult<Json<Listing>> {
    let filter = q.filter()?;

    // The whole library unless asked for less: a Netflix import alone brings
    // six hundred titles, an AniList one ten thousand, and the page has no
    // "load more".
    let page = Page {
        sort: q.sort.as_deref(),
        order: q.order.as_deref(),
        limit: q.limit.unwrap_or(MOST_TITLES).clamp(1, MOST_TITLES),
        offset: q.offset.unwrap_or(0).max(0),
    };

    let (pool, me) = (&state.pool, auth.user_id());
    let titles = async {
        // The Bookshelf, or a page of a list, is a small part of a large
        // library: its titles first, then the facts of those alone.
        if q.limit.is_some() || matches!(filter.shelf, Some(store::Shelf::Read)) {
            let rows = store::library_titles(pool, me, &filter, &page).await?;
            store::build_items(pool, me, rows).await
        } else {
            let (rows, facts) = tokio::try_join!(
                store::library_titles(pool, me, &filter, &page),
                store::ItemFacts::load(pool, me),
            )?;
            Ok(rows.into_iter().map(|t| facts.item(t)).collect())
        }
    };
    let (items, counts, genres) = tokio::try_join!(
        titles,
        store::library_counts(pool, me, &filter),
        store::library_genres(pool, me, filter.shelf),
    )?;

    Ok(Json(Listing {
        items: items.into_iter().map(store::LibraryItem::as_card).collect(),
        counts: to_map(counts),
        genres,
    }))
}

/// The list as it is sent. Written straight from the items: going through a
/// `Value` first made a map of every one of ten thousand titles.
#[derive(Serialize)]
pub struct Listing {
    items: Vec<store::LibraryItem>,
    counts: Value,
    genres: Vec<String>,
}

impl ListQuery {
    /// What the list narrows by, checked.
    pub fn filter(&self) -> AppResult<LibraryFilter> {
        if let Some(status) = &self.status {
            if !store::STATUSES.contains(&status.as_str()) {
                return Err(AppError::BadRequest(format!("unknown status {status}")));
            }
        }
        let shelf = match self.shelf.as_deref() {
            None => None,
            Some(s) => Some(
                store::Shelf::parse(s)
                    .ok_or_else(|| AppError::BadRequest(format!("unknown shelf {s}")))?,
            ),
        };
        Ok(LibraryFilter {
            status: self.status.clone(),
            shelf,
            kind: self.kind.clone(),
            genre: self.genre.clone(),
            term: self.q.clone(),
            favourite: self.favourite == Some(true),
            rewatched: self.rewatched == Some(true),
            shared: false,
        })
    }
}

pub use crate::store::to_map;

/// Counts for the library header and the first cut of the stats page.
pub async fn stats(auth: Auth, State(state): State<AppState>) -> AppResult<Json<Value>> {
    let f = store::library_figures(&state.pool, auth.user_id()).await?;
    Ok(Json(json!({
        "by_status": to_map(f.by_status),
        "by_kind": to_map(f.by_kind),
        "films_watched": f.films_watched,
        "episodes_watched": f.episodes_watched,
        "minutes_watched": f.minutes.unwrap_or(0.0).round() as i64,
        "mean_rating": f.mean_rating,
    })))
}

#[derive(Deserialize)]
pub struct UpsertBody {
    #[serde(flatten)]
    pub patch: LibraryPatch,
    /// How far in, for a title followed as a count: a manga's chapters read.
    #[serde(default)]
    pub progress: Option<i64>,
    /// Pull every season into the local database. Default on for shows: it is
    /// what makes progress, and "up next" work straight away.
    #[serde(default = "yes")]
    pub sync_seasons: bool,
}

fn yes() -> bool {
    true
}

pub async fn upsert(
    auth: Auth,
    State(state): State<AppState>,
    Path(title_id): Path<i64>,
    Json(body): Json<UpsertBody>,
) -> AppResult<Json<Value>> {
    let kind = catalog::get_title(&state.pool, title_id).await?.kind;
    let before = store::get_entry(&state.pool, auth.user_id(), title_id).await?;
    let is_new = before.is_none();
    store::apply_patch(&state.pool, auth.user_id(), title_id, &body.patch).await?;

    // Finishing a film is watching it: without a watch it would never reach
    // the diary or the stats. A film already watched keeps its history.
    let finished_now = body.patch.status.as_deref() == Some("completed")
        && before.as_ref().map(|e| e.status.as_str()) != Some("completed");
    if kind == "movie" && finished_now {
        let now = chrono::Utc::now().stamp();
        store::add_first_film_watch(&state.pool, auth.user_id(), title_id, &now, false, "tick")
            .await?;
    }

    if let Some(count) = body.progress {
        release::set_count(&state.pool, auth.user_id(), title_id, count).await?;
    }

    if kind == "tv" && is_new && body.sync_seasons {
        if let Err(e) = catalog::ensure_episodes(&state, title_id, None).await {
            tracing::warn!(error = %e, "could not sync every season");
        }
    }

    let row = catalog::get_title(&state.pool, title_id).await?;
    let item = store::build_item(&state.pool, auth.user_id(), row).await?;
    Ok(Json(json!({ "item": item })))
}

pub async fn remove(
    auth: Auth,
    State(state): State<AppState>,
    Path(title_id): Path<i64>,
) -> AppResult<Json<Value>> {
    if store::get_entry(&state.pool, auth.user_id(), title_id)
        .await?
        .is_none()
    {
        return Err(AppError::NotFound("not in your library".into()));
    }
    store::remove_entry(&state.pool, auth.user_id(), title_id).await?;
    Ok(Json(json!({ "ok": true })))
}

/// One action on many titles, in one request.
#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum BulkBody {
    Remove {
        title_ids: Vec<i64>,
    },
    /// What `remove`, `status` or `favourite` said a moment ago.
    Restore {
        entries: Vec<EntryRecord>,
    },
    /// What `watched` said a moment ago: the titles as they were, with the
    /// watches and chapters marking added taken back.
    Unmark {
        entries: Vec<EntryRecord>,
    },
    Watched {
        title_ids: Vec<i64>,
        #[serde(flatten)]
        marking: Marking,
    },
    Status {
        title_ids: Vec<i64>,
        status: String,
        /// When a title moved to Completed was watched.
        #[serde(flatten)]
        marking: Marking,
    },
    Favourite {
        title_ids: Vec<i64>,
        favourite: bool,
    },
    Shelf {
        title_ids: Vec<i64>,
        shelf_id: i64,
    },
    /// Into the library with one status: titles Frog has (`title_ids`) and
    /// titles named by their provider (`refs`), such as a studio's.
    Add {
        #[serde(default)]
        title_ids: Vec<i64>,
        #[serde(default)]
        refs: Vec<bulk::ProviderRef>,
        status: String,
        #[serde(flatten)]
        marking: Marking,
    },
}

pub async fn bulk(
    auth: Auth,
    State(state): State<AppState>,
    Json(body): Json<BulkBody>,
) -> AppResult<Json<Value>> {
    let me = auth.user_id();
    let pool = &state.pool;
    // Who it was with is checked before anything is written.
    if let BulkBody::Add { marking, .. }
    | BulkBody::Watched { marking, .. }
    | BulkBody::Status { marking, .. } = &body
    {
        if let Some(with) = marking.with.as_deref() {
            crate::together::allowed(pool, me, with).await?;
        }
    }
    Ok(Json(match body {
        BulkBody::Add {
            mut title_ids,
            refs,
            status,
            marking,
        } => {
            let count = title_ids.len() + refs.len();
            if count == 0 {
                return Err(AppError::BadRequest("choose at least one title".into()));
            }
            if count > bulk::MAX_ADD {
                return Err(AppError::BadRequest(format!(
                    "add at most {} titles at once",
                    bulk::MAX_ADD
                )));
            }
            title_ids.extend(bulk::resolve_refs(&state, &refs).await?);
            let since = crate::together::newest_watch(pool, me).await?;
            let added = bulk::add(&state, me, &title_ids, &status, &marking).await?;
            if let Some(with) = marking.with.as_deref() {
                crate::together::after(&state, me, since, &added.added, Some(with)).await?;
            }
            json!(added)
        }
        BulkBody::Remove { title_ids } => {
            bulk::check_size(&title_ids)?;
            json!({ "before": bulk::remove(pool, me, &title_ids).await? })
        }
        BulkBody::Restore { mut entries } => {
            undo_checked(pool, me, &mut entries).await?;
            json!({ "restored": store::restore_entries(pool, me, &entries, false).await? })
        }
        BulkBody::Unmark { mut entries } => {
            undo_checked(pool, me, &mut entries).await?;
            json!({ "restored": store::restore_entries(pool, me, &entries, true).await? })
        }
        BulkBody::Watched { title_ids, marking } => {
            bulk::check_size(&title_ids)?;
            let since = crate::together::newest_watch(pool, me).await?;
            let marked = bulk::mark_watched(&state, me, &title_ids, &marking, false).await?;
            if let Some(with) = marking.with.as_deref() {
                crate::together::after(&state, me, since, &title_ids, Some(with)).await?;
            }
            json!(marked)
        }
        BulkBody::Status {
            title_ids,
            status,
            marking,
        } => {
            bulk::check_size(&title_ids)?;
            if !store::STATUSES.contains(&status.as_str()) {
                return Err(AppError::BadRequest(format!("unknown status {status}")));
            }
            if status == "completed" {
                let since = crate::together::newest_watch(pool, me).await?;
                let marked = bulk::mark_watched(&state, me, &title_ids, &marking, true).await?;
                if let Some(with) = marking.with.as_deref() {
                    crate::together::after(&state, me, since, &title_ids, Some(with)).await?;
                }
                json!(marked)
            } else {
                json!({ "before": bulk::set_status(pool, me, &title_ids, &status).await? })
            }
        }
        BulkBody::Favourite {
            title_ids,
            favourite,
        } => {
            bulk::check_size(&title_ids)?;
            json!({ "before": bulk::set_favourite(pool, me, &title_ids, favourite).await? })
        }
        BulkBody::Shelf {
            title_ids,
            shelf_id,
        } => {
            bulk::check_size(&title_ids)?;
            json!({ "added": bulk::add_to_shelf(pool, me, shelf_id, &title_ids).await? })
        }
    }))
}

/// What an undo sends back is the browser's word: no more titles than any
/// other action takes, and nobody named on a watch this account may not name.
async fn undo_checked(
    pool: &sqlx::SqlitePool,
    me: i64,
    entries: &mut [EntryRecord],
) -> AppResult<()> {
    if entries.len() > bulk::MAX_TITLES {
        return Err(AppError::BadRequest("too many titles at once".into()));
    }
    crate::together::keep_nameable(pool, me, entries).await
}
