//! Profiles: what another account is watching. Reading one needs no
//! session; comparing and following do. A private, switched-off or
//! unconfirmed profile answers exactly like a missing one, so looking does
//! not reveal who has an account. One that accepts its followers shows a
//! signed-in member its name and picture, and can be asked. Following
//! someone is here too (`follows.rs`).

use axum::extract::{Path, Query, State};
use axum::http::{header, HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::{json, Value};

use crate::auth::{Auth, Viewer};
use crate::badges::{self, Size};
use crate::error::{AppError, AppResult};
use crate::profiles::{self, CardRow};
use crate::routes::badges::{png, shaped};
use crate::routes::library::{to_map, ListQuery};
use crate::state::AppState;
use crate::store::{self, Page, SharedItem};
use crate::taste;

/// A page of someone's library, unless asked for less, and the most at once.
const SHARED_PAGE: i64 = 60;
const SHARED_MOST: i64 = 1000;

#[derive(serde::Deserialize)]
pub struct FindPeople {
    #[serde(default)]
    pub q: String,
}

/// You and everyone whose profile you may see; or anyone by name.
pub async fn list(
    auth: Auth,
    State(state): State<AppState>,
    Query(find): Query<FindPeople>,
) -> AppResult<Json<Value>> {
    let rows = profiles::listed(&state.pool, auth.user_id(), &find.q).await?;
    let mut out = Vec::with_capacity(rows.len());
    for (user_id, username, display_name, me, avatar, following, follows_you, locked, requested) in
        rows
    {
        // Only the badges they show, even on your own card.
        let held = if locked {
            Vec::new()
        } else {
            badges::held(&state.pool, user_id, false).await?
        };
        out.push(json!({
            "username": username, "display_name": display_name, "me": me, "avatar": avatar,
            "following": following, "follows_you": follows_you,
            "locked": locked, "requested": requested,
            "badges": shaped(&username, &held),
        }));
    }
    Ok(Json(json!({ "profiles": out })))
}

/// Block someone: neither of you sees the other, and neither follows the
/// other. Found by name alone, so a blocked account can be unblocked.
pub async fn block(
    auth: Auth,
    State(state): State<AppState>,
    Path(username): Path<String>,
) -> AppResult<Json<Value>> {
    let other = crate::privacy::account_id(&state.pool, &username).await?;
    crate::privacy::block(&state.pool, auth.user_id(), other).await?;
    Ok(Json(json!({ "blocked": true })))
}

pub async fn unblock(
    auth: Auth,
    State(state): State<AppState>,
    Path(username): Path<String>,
) -> AppResult<Json<Value>> {
    let other = crate::privacy::account_id(&state.pool, &username).await?;
    crate::privacy::unblock(&state.pool, auth.user_id(), other).await?;
    Ok(Json(json!({ "blocked": false })))
}

/// Mute someone: their watching leaves your Activity and Home.
pub async fn mute(
    auth: Auth,
    State(state): State<AppState>,
    Path(username): Path<String>,
) -> AppResult<Json<Value>> {
    let other = crate::privacy::account_id(&state.pool, &username).await?;
    crate::privacy::mute(&state.pool, auth.user_id(), other).await?;
    Ok(Json(json!({ "muted": true })))
}

pub async fn unmute(
    auth: Auth,
    State(state): State<AppState>,
    Path(username): Path<String>,
) -> AppResult<Json<Value>> {
    let other = crate::privacy::account_id(&state.pool, &username).await?;
    crate::privacy::unmute(&state.pool, auth.user_id(), other).await?;
    Ok(Json(json!({ "muted": false })))
}

#[derive(serde::Deserialize)]
pub struct ReportBody {
    reason: String,
    note: Option<String>,
}

/// Report someone to the administrators.
pub async fn report(
    auth: Auth,
    State(state): State<AppState>,
    Path(username): Path<String>,
    Json(body): Json<ReportBody>,
) -> AppResult<Json<Value>> {
    let other = crate::privacy::account_id(&state.pool, &username).await?;
    crate::privacy::report(
        &state,
        auth.user_id(),
        other,
        &body.reason,
        body.note.as_deref(),
    )
    .await?;
    Ok(Json(json!({ "reported": true })))
}

/// Follow someone: their watching joins your Activity and Your people. One
/// who accepts their followers is asked instead.
pub async fn follow(
    auth: Auth,
    State(state): State<AppState>,
    Path(username): Path<String>,
) -> AppResult<Json<Value>> {
    let me = auth.user_id();
    let user_id = match visible(&state, me, &username).await {
        Ok(user) => user.0,
        Err(AppError::NotFound(_)) => {
            let other = profiles::locked(&state.pool, me, &username).await?.0;
            if crate::follows::ask(&state.pool, me, other).await? {
                crate::follows::tell_asked(&state, me, other).await?;
            }
            return Ok(Json(json!({ "following": false, "requested": true })));
        }
        Err(e) => return Err(e),
    };
    if crate::follows::follow(&state.pool, me, user_id).await? {
        crate::follows::tell_followed(&state, me, user_id).await?;
    }
    Ok(Json(json!({ "following": true, "requested": false })))
}

pub async fn unfollow(
    auth: Auth,
    State(state): State<AppState>,
    Path(username): Path<String>,
) -> AppResult<Json<Value>> {
    let me = auth.user_id();
    let user_id = match visible(&state, me, &username).await {
        Ok(user) => user.0,
        Err(AppError::NotFound(_)) => profiles::locked(&state.pool, me, &username).await?.0,
        Err(e) => return Err(e),
    };
    crate::follows::unfollow(&state.pool, me, user_id).await?;
    Ok(Json(json!({ "following": false, "requested": false })))
}

/// Accept someone who asked to follow you.
pub async fn accept(
    auth: Auth,
    State(state): State<AppState>,
    Path(username): Path<String>,
) -> AppResult<Json<Value>> {
    let asker = crate::privacy::account_id(&state.pool, &username).await?;
    crate::follows::accept(&state.pool, auth.user_id(), asker).await?;
    crate::follows::forget_asked(&state.pool, asker, auth.user_id()).await?;
    crate::follows::tell_accepted(&state, auth.user_id(), asker).await?;
    Ok(Json(json!({ "accepted": true })))
}

/// Decline someone who asked to follow you. They are not told.
pub async fn decline(
    auth: Auth,
    State(state): State<AppState>,
    Path(username): Path<String>,
) -> AppResult<Json<Value>> {
    let asker = crate::privacy::account_id(&state.pool, &username).await?;
    crate::follows::drop_request(&state.pool, asker, auth.user_id()).await?;
    crate::follows::forget_asked(&state.pool, asker, auth.user_id()).await?;
    Ok(Json(json!({ "accepted": false })))
}

/// Take someone out of your followers. They are not told.
pub async fn remove_follower(
    auth: Auth,
    State(state): State<AppState>,
    Path(username): Path<String>,
) -> AppResult<Json<Value>> {
    let follower = crate::privacy::account_id(&state.pool, &username).await?;
    crate::follows::unfollow(&state.pool, follower, auth.user_id()).await?;
    Ok(Json(json!({ "follows_you": false })))
}

fn cards(rows: Vec<CardRow>) -> Vec<Value> {
    rows.into_iter()
        .map(|(kind, id, name, poster_path, rating)| {
            json!({ "id": id, "kind": kind, "name": name, "poster_path": poster_path, "rating": rating })
        })
        .collect()
}

/// What someone is watching, each show with where they are in it: how many
/// episodes of how many, and the one they are on. A manga they are reading
/// says how many chapters.
async fn watching_cards(
    pool: &sqlx::SqlitePool,
    user_id: i64,
    rows: Vec<CardRow>,
) -> AppResult<Vec<Value>> {
    let mut out = Vec::with_capacity(rows.len());
    for (kind, id, name, poster_path, rating) in rows {
        let mut card = json!({ "id": id, "kind": kind, "name": name,
                               "poster_path": poster_path, "rating": rating });
        if kind == "tv" {
            let progress = store::progress(pool, user_id, id).await?;
            card["progress"] = json!({ "watched": progress.watched, "total": progress.total });
            if let Some(next) = store::next_episode(pool, user_id, id).await? {
                card["next"] = json!({ "season": next.season_number,
                                       "episode": next.episode_number,
                                       "name": next.name });
            }
        } else if kind == "manga" || kind == "book" || kind == "comic" {
            let read = store::counted_progress(pool, user_id, id)
                .await?
                .unwrap_or(0);
            let (total, by_page) = profiles::chapter_count(pool, id).await?;
            card["progress"] = json!({ "watched": read, "total": total, "by_page": by_page });
        }
        out.push(card);
    }
    Ok(out)
}

/// Everything someone has rated, best first, each show with its seasons'
/// ratings: what a profile's Ratings tab lists.
pub async fn ratings(
    viewer: Viewer,
    State(state): State<AppState>,
    Path(username): Path<String>,
) -> AppResult<Json<Value>> {
    let user_id = visible(&state, viewer.user_id(), &username).await?.0;
    let pool = &state.pool;
    // The list names titles and where each stands, so a hidden library keeps it too.
    let privacy = profiles::privacy(pool, user_id).await?;
    if ["ratings", "library"]
        .iter()
        .any(|part| privacy.keeps(part, user_id, viewer.user_id()))
    {
        return Err(AppError::NotFound("no such profile".into()));
    }
    let (mut rows, seasons) = profiles::rated(pool, user_id).await?;
    if user_id != viewer.user_id() {
        let private = crate::privacy::private_titles(pool, user_id).await?;
        rows.retain(|row| !private.contains(&row.1));
    }
    // A Bookshelf switched off keeps what is read off the profile, ratings too.
    let reading = crate::bookshelf::shown(pool, user_id).await?;
    let mut list: Vec<Value> = rows
        .into_iter()
        .filter(|row| reading || !matches!(row.0.as_str(), "manga" | "book" | "comic"))
        .map(|(kind, id, name, poster_path, status, rating)| {
            let parts: Vec<Value> = seasons
                .iter()
                .filter(|s| s.0 == id)
                .map(|s| json!({ "season": s.1, "first_episode": s.2, "rating": s.3 }))
                .collect();
            // A show rated only by its seasons stands at their average.
            let own = rating.or_else(|| {
                let r: Vec<f64> = seasons.iter().filter(|s| s.0 == id).map(|s| s.3).collect();
                (!r.is_empty()).then(|| r.iter().sum::<f64>() / r.len() as f64)
            });
            json!({ "id": id, "kind": kind, "name": name, "poster_path": poster_path,
                    "status": status, "rating": own, "seasons": parts })
        })
        .collect();
    list.sort_by(|a, b| {
        b["rating"]
            .as_f64()
            .unwrap_or(0.0)
            .total_cmp(&a["rating"].as_f64().unwrap_or(0.0))
            .then_with(|| {
                a["name"]
                    .as_str()
                    .unwrap_or_default()
                    .cmp(b["name"].as_str().unwrap_or_default())
            })
    });
    Ok(Json(json!({ "ratings": list })))
}

/// The viewer's library beside someone else's: what both have, with both
/// ratings, and what only one of them has.
pub async fn compare(
    auth: Auth,
    State(state): State<AppState>,
    Path(username): Path<String>,
) -> AppResult<Json<Value>> {
    let other = visible(&state, auth.user_id(), &username).await?.0;
    if other == auth.user_id() {
        return Err(AppError::BadRequest(
            "Compare with someone else's library.".into(),
        ));
    }
    let pool = &state.pool;
    // Comparing would show the library, and both ratings side by side.
    let privacy = profiles::privacy(pool, other).await?;
    if privacy.keeps("library", other, auth.user_id()) {
        return Err(AppError::NotFound("no such profile".into()));
    }
    let scores = !privacy.keeps("ratings", other, auth.user_id());
    let mine = taste::library_of(pool, auth.user_id()).await?;
    let mut theirs = taste::library_of(pool, other).await?;
    if !scores {
        for held in &mut theirs {
            held.rating = None;
        }
    }
    let compared = taste::compare(&mine, &theirs);

    let together = crate::together::between(pool, auth.user_id(), other).await?;

    let mut ids: Vec<i64> = mine
        .iter()
        .chain(&theirs)
        .map(|h| h.title_id)
        .chain(together.iter().map(|(id, _)| *id))
        .collect();
    ids.sort_unstable();
    ids.dedup();
    let titles = profiles::titles_by_id(pool, &ids).await?;
    let card = |h: &taste::Held| {
        let (kind, name, poster) = titles.get(&h.title_id).cloned().unwrap_or_default();
        json!({ "id": h.title_id, "kind": kind, "name": name, "poster_path": poster,
                "status": h.status, "rating": h.rating })
    };
    Ok(Json(json!({
        "taste": if scores { taste::between(pool, auth.user_id(), other).await? } else { None },
        "both": compared.both.iter().map(|(m, t)| json!({
            "title": card(t), "mine": { "status": m.status, "rating": m.rating },
            "theirs": { "status": t.status, "rating": t.rating },
        })).collect::<Vec<_>>(),
        "only_theirs": compared.only_theirs.iter().map(card).collect::<Vec<_>>(),
        "only_mine": compared.only_mine.iter().map(card).collect::<Vec<_>>(),
        "together": together.iter().map(|(id, days)| {
            let (kind, name, poster) = titles.get(id).cloned().unwrap_or_default();
            json!({ "id": id, "kind": kind, "name": name, "poster_path": poster, "days": days })
        }).collect::<Vec<_>>(),
    })))
}

/// Find an account whose profile this viewer may see.
async fn visible(state: &AppState, viewer: i64, username: &str) -> AppResult<profiles::UserRow> {
    profiles::visible(&state.pool, viewer, username).await
}

/// A profile waiting behind its owner's yes: a name, a picture and whether
/// the viewer asked. The rest is empty rather than missing, so the app draws
/// it as any other.
async fn locked_profile(
    pool: &sqlx::SqlitePool,
    viewer: i64,
    username: &str,
) -> AppResult<Json<Value>> {
    let (user_id, username, display_name, picture) =
        profiles::locked(pool, viewer, username).await?;
    let (_, follows_you) = crate::follows::between(pool, viewer, user_id).await?;
    Ok(Json(json!({
        "username": username,
        "display_name": display_name,
        "avatar": picture.map(|at| store::picture_address(&username, "avatar", &at)),
        "locked": true,
        "requested": crate::follows::asked(pool, viewer, user_id).await?,
        "me": false,
        "public": false,
        "following": false,
        "follows_you": follows_you,
        "muted": crate::privacy::is_muted(pool, viewer, user_id).await?,
        "hidden": profiles::HIDEABLE,
        "stats": null,
        "taste": null,
        "badges": [], "genres": [], "pinned": [], "watching": [],
        "reading": [], "favourites": [], "recent": [],
    })))
}

pub async fn get(
    viewer: Viewer,
    State(state): State<AppState>,
    Path(username): Path<String>,
) -> AppResult<Json<Value>> {
    let pool = &state.pool;
    let (user_id, username, joined, public, display_name, bio, banner_backdrop, pins_json) =
        match visible(&state, viewer.user_id(), &username).await {
            Ok(user) => user,
            Err(AppError::NotFound(_)) => {
                return locked_profile(pool, viewer.user_id(), &username).await
            }
            Err(e) => return Err(e),
        };
    let privacy = profiles::privacy(pool, user_id).await?;
    let keeps = |part: &str| privacy.keeps(part, user_id, viewer.user_id());
    let facts = profiles::facts(pool, user_id, &pins_json).await?;
    let f = &facts.figures;
    let (longest, current) = &f.streaks;
    let images = facts.images;
    let image_url = |kind: &str| {
        images
            .iter()
            .find(|(k, _)| k == kind)
            .map(|(_, at)| store::picture_address(&username, kind, at))
    };

    // Past `visible`, so a private or switched-off account never gets this far,
    // and never of yourself: you would match perfectly and learn nothing.
    let taste = if user_id == viewer.user_id() || !viewer.signed_in() || keeps("ratings") {
        None
    } else {
        taste::between(pool, viewer.user_id(), user_id).await?
    };
    let (following, follows_you) = crate::follows::between(pool, viewer.user_id(), user_id).await?;
    let (followers, follows) = crate::follows::counts(pool, user_id).await?;

    // What stays with the owner: a hidden library takes its rows of titles,
    // hidden ratings every score, hidden stats the figures and genres.
    let mut out = json!({
        "username": username,
        "display_name": display_name,
        "bio": bio,
        "joined": joined,
        "public": public,
        "me": user_id == viewer.user_id(),
        "following": following,
        "follows_you": follows_you,
        "followers": followers,
        "follows": follows,
        "bookshelf": crate::bookshelf::shown(pool, user_id).await?,
        "taste": taste,
        "avatar": image_url("avatar"),
        "banner": image_url("banner"),
        "banner_backdrop": banner_backdrop,
        "banner_position": facts.look.banner_position,
        "banner_top_position": facts.look.banner_top_position,
        "profile_color": facts.look.profile_color,
        "profile_shade": facts.look.profile_shade,
        "banner_height": facts.look.banner_height,
        "badges": shaped(&username, &badges::held(pool, user_id, false).await?),
        "stats": {
            "films": f.films,
            "episodes": f.episodes,
            "shows": f.shows,
            "chapters": facts.chapters,
            "pages": facts.pages,
            "minutes": f.minutes.round() as i64,
            "library": f.library,
            "completed": f.completed,
            "favourites": facts.favourites_count,
            "mean_rating": f.mean_rating,
            "streak": current.days,
            "longest_streak": longest.days,
        },
        "genres": f.genres.iter().map(|(name, titles)| json!({ "name": name, "titles": titles })).collect::<Vec<_>>(),
        "pinned": cards(facts.pinned),
        "watching": watching_cards(pool, user_id, facts.watching).await?,
        // Manga and books only where their owner shows the Bookshelf.
        "reading": if crate::bookshelf::shown(pool, user_id).await? {
            watching_cards(pool, user_id, facts.reading).await?
        } else {
            Vec::new()
        },
        "favourites": cards(facts.favourites),
        "recent": cards(facts.recent),
        "hidden": if user_id == viewer.user_id() { Vec::new() } else { privacy.hides.clone() },
        "visibility": if user_id == viewer.user_id() { Some(&privacy.visibility) } else { None },
    });
    if keeps("library") {
        for rows in ["watching", "reading", "favourites", "recent"] {
            out[rows] = json!([]);
        }
    }
    if user_id != viewer.user_id() {
        let private = crate::privacy::private_titles(pool, user_id).await?;
        for rows in ["pinned", "watching", "reading", "favourites", "recent"] {
            if let Some(list) = out[rows].as_array_mut() {
                list.retain(|card| card["id"].as_i64().is_none_or(|id| !private.contains(&id)));
            }
        }
        out["muted"] = json!(crate::privacy::is_muted(pool, viewer.user_id(), user_id).await?);
    }
    if keeps("stats") {
        out["stats"] = Value::Null;
        out["genres"] = json!([]);
    }
    if keeps("ratings") {
        if let Some(stats) = out["stats"].as_object_mut() {
            stats.insert("mean_rating".into(), Value::Null);
        }
        for rows in ["pinned", "watching", "reading", "favourites", "recent"] {
            if let Some(list) = out[rows].as_array_mut() {
                for card in list {
                    card["rating"] = Value::Null;
                }
            }
        }
    }
    Ok(Json(out))
}

/// Someone's whole library, read only, a page at a time: having the profile
/// on is the only switch, so `visible` answers for this too. It carries
/// `SharedItem`s, which have no notes to give away.
pub async fn library(
    viewer: Viewer,
    State(state): State<AppState>,
    Path(username): Path<String>,
    Query(q): Query<ListQuery>,
) -> AppResult<Json<Value>> {
    let owner = visible(&state, viewer.user_id(), &username).await?;
    let privacy = profiles::privacy(&state.pool, owner.0).await?;
    if privacy.keeps("library", owner.0, viewer.user_id()) {
        return Err(AppError::NotFound("no such library".into()));
    }
    let scores = !privacy.keeps("ratings", owner.0, viewer.user_id());
    // Manga and books only through the bookshelf, which its owner may hide.
    let reading = q.shelf.as_deref() == Some("read")
        || matches!(q.kind.as_deref(), Some("book" | "manga" | "comic"));
    if reading && !crate::bookshelf::shown(&state.pool, owner.0).await? {
        return Err(AppError::NotFound("no such bookshelf".into()));
    }
    let (user_id, username, display_name) = (owner.0, owner.1, owner.4);
    let pool = &state.pool;
    let mut filter = q.filter()?;
    filter.shared = user_id != viewer.user_id();
    let page = Page {
        sort: q.sort.as_deref(),
        order: q.order.as_deref(),
        limit: q.limit.unwrap_or(SHARED_PAGE).clamp(1, SHARED_MOST),
        offset: q.offset.unwrap_or(0).max(0),
    };

    let rows = store::library_titles(pool, user_id, &filter, &page).await?;
    let items: Vec<SharedItem> = store::build_items(pool, user_id, rows)
        .await?
        .into_iter()
        .map(SharedItem::from)
        .map(|mut item| {
            if !scores {
                if let Some(entry) = item.entry.as_mut() {
                    entry.rating = None;
                }
            }
            item
        })
        .collect();
    let counts = store::library_counts(pool, user_id, &filter).await?;
    let total: i64 = counts
        .iter()
        .filter(|(status, _)| filter.status.as_ref().is_none_or(|s| s == status))
        .map(|(_, n)| n)
        .sum();
    let genres = store::library_genres(pool, user_id, filter.shelf).await?;

    Ok(Json(json!({
        "owner": { "username": username, "display_name": display_name },
        "items": items,
        "total": total,
        "counts": to_map(counts),
        "genres": genres,
    })))
}

/// Someone's bookshelf, read only, when they show it: their manga and books.
pub async fn bookshelf(
    viewer: Viewer,
    state: State<AppState>,
    username: Path<String>,
    Query(mut q): Query<ListQuery>,
) -> AppResult<Json<Value>> {
    q.shelf = Some("read".into());
    if !matches!(q.kind.as_deref(), Some("book" | "manga" | "comic")) {
        q.kind = None;
    }
    library(viewer, state, username, Query(q)).await
}

/// A profile picture or banner, to whoever may see the profile; the picture
/// also to whoever may ask to follow it.
pub async fn image(
    viewer: Viewer,
    State(state): State<AppState>,
    Path((username, kind)): Path<(String, String)>,
    headers: HeaderMap,
) -> AppResult<Response> {
    let user_id = match visible(&state, viewer.user_id(), &username).await {
        Ok(user) => user.0,
        Err(AppError::NotFound(_)) if kind == "avatar" => {
            profiles::locked(&state.pool, viewer.user_id(), &username)
                .await?
                .0
        }
        Err(e) => return Err(e),
    };
    let row = profiles::picture(&state.pool, user_id, &kind).await?;
    let Some((mime, bytes, updated_at)) = row else {
        return Err(AppError::NotFound("no picture".into()));
    };
    let etag = format!("\"{}\"", updated_at.replace(['"', ' '], ""));
    let mut response = if headers
        .get(header::IF_NONE_MATCH)
        .and_then(|v| v.to_str().ok())
        == Some(etag.as_str())
    {
        StatusCode::NOT_MODIFIED.into_response()
    } else {
        bytes.into_response()
    };
    let h = response.headers_mut();
    if let Ok(v) = HeaderValue::from_str(&mime) {
        h.insert(header::CONTENT_TYPE, v);
    }
    if let Ok(v) = HeaderValue::from_str(&etag) {
        h.insert(header::ETAG, v);
    }
    // Private: the profile may be hidden later, so no shared cache keeps it.
    h.insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("private, max-age=86400"),
    );
    Ok(response)
}

/// A badge's picture, through the profile of someone holding it: only to
/// whoever may see that profile, and a hidden badge only to its holder.
pub async fn badge_image(
    viewer: Viewer,
    State(state): State<AppState>,
    Path((username, id, size)): Path<(String, i64, String)>,
    headers: HeaderMap,
) -> AppResult<Response> {
    let user = visible(&state, viewer.user_id(), &username).await?;
    let size = Size::parse(&size).ok_or_else(|| AppError::NotFound("no picture".into()))?;
    if !badges::seen(&state.pool, user.0, id).await? {
        return Err(AppError::NotFound("no picture".into()));
    }
    let (bytes, version) = badges::picture(&state.pool, id, size)
        .await?
        .ok_or_else(|| AppError::NotFound("no picture".into()))?;
    Ok(png(bytes, "image/png", &version, &headers))
}
