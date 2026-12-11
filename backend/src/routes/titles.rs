use crate::clock::Stamp;
use axum::extract::{Path, Query, State};
use axum::Json;
use chrono::Duration;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::auth::Auth;
use crate::auth::Viewer;
use crate::catalog::{self, ExternalId};
use crate::error::{AppError, AppResult};
use crate::state::AppState;
use crate::store;
use crate::tmdb::facts;
use crate::tmdb::models::{self, EpisodeInfo, SearchItem};

#[derive(Serialize)]
pub struct EpisodeView {
    #[serde(flatten)]
    pub info: EpisodeInfo,
    pub watched: bool,
    pub watch_count: i64,
    pub rating: Option<f64>,
    pub notes: Option<String>,
    /// When the latest watch was, so taking back an untick restores it.
    pub watched_at: Option<String>,
    pub undated: bool,
    /// The moment it comes out, when AniList or TVmaze knows the time.
    pub air_at: Option<String>,
}

/// A title as a provider's address names it: `movie/550` and `tv/1399` are
/// TMDB's, `anilist/21` AniList's, `openlibrary/82563` Open Library's
/// work `OL82563W`. `tv/-21` is how an AniList-only title was
/// addressed before Frog had ids of its own, and still finds it.
pub fn provider_address(kind: &str, id: i64) -> AppResult<ExternalId> {
    match kind {
        "movie" | "tv" if id > 0 => Ok(ExternalId::tmdb(kind, id)),
        "movie" | "tv" if id < 0 => Ok(ExternalId::AniList(-id)),
        "anilist" if id > 0 => Ok(ExternalId::AniList(id)),
        "openlibrary" if id > 0 => Ok(ExternalId::OpenLibrary(id)),
        _ => Err(AppError::NotFound("no such title".into())),
    }
}

/// The title a provider's address names, put in the catalog if it is new.
/// An AniList address for something TMDB has (reached from a person, a
/// studio or a related work) is that TMDB title: no second copy is made. One
/// a sync already keeps, because its place is not certain, stays what it is.
/// A title new to Frog comes back with the detail just read for it, so the
/// page does not read it a second time.
pub async fn by_address(state: &AppState, kind: &str, id: i64) -> AppResult<(i64, Option<Value>)> {
    let address = provider_address(kind, id)?;
    if let Some(title_id) = catalog::find(&state.pool, &address).await? {
        return Ok((title_id, None));
    }
    let address = match address {
        ExternalId::AniList(media_id) => {
            let mapped = crate::anilist::tmdb_of(&state.pool, media_id).await?;
            match mapped {
                Some((kind, tmdb_id)) => ExternalId::tmdb(&kind, tmdb_id),
                None => address,
            }
        }
        other => other,
    };
    let (title_id, detail) = catalog::ensure(state, &address).await?;
    Ok((title_id, Some(detail)))
}

/// A title page reached by a provider's address. The answer carries Frog's
/// id, which the page then uses as its own address.
pub async fn detail(
    viewer: Viewer,
    State(state): State<AppState>,
    Path((kind, id)): Path<(String, i64)>,
) -> AppResult<Json<Value>> {
    let (title_id, read) = by_address(&state, &kind, id).await?;
    detail_of(&state, viewer.user_id(), title_id, read).await
}

/// One request per title page. Everything the page draws above the fold comes
/// back here; seasons are fetched lazily as they are opened.
pub async fn detail_by_id(
    viewer: Viewer,
    State(state): State<AppState>,
    Path(title_id): Path<i64>,
) -> AppResult<Json<Value>> {
    detail_of(&state, viewer.user_id(), title_id, None).await
}

/// What other sites score a title, and its age rating. Apart from the page
/// itself, since a first look may ask another site.
pub async fn scores(
    _: Viewer,
    State(state): State<AppState>,
    Path(title_id): Path<i64>,
) -> AppResult<Json<Value>> {
    catalog::get_title(&state.pool, title_id).await?;
    Ok(Json(crate::ratings::for_page(&state, title_id).await?))
}

/// A title's page for one account, as `detail_by_id` answers it.
pub async fn detail_for(state: &AppState, user_id: i64, title_id: i64) -> AppResult<Json<Value>> {
    detail_of(state, user_id, title_id, None).await
}

async fn detail_of(
    state: &AppState,
    user_id: i64,
    title_id: i64,
    read: Option<Value>,
) -> AppResult<Json<Value>> {
    let (mut row, raw) = match read {
        Some(raw) => (catalog::get_title(&state.pool, title_id).await?, raw),
        None => catalog::load(state, title_id).await?,
    };
    // fanart.tv draws logos for films and shows only.
    if row.logo_path.is_none() && row.kind != "book" {
        row.logo_path = crate::fanart::first_look(state, title_id).await;
    }
    let kind = row.kind.clone();
    let external = catalog::externals(&state.pool, title_id).await?;
    let anilist_only = external.primary == Some("anilist");
    let item = store::build_item(&state.pool, user_id, row).await?;

    let collection = match item.title.collection_id {
        Some(cid) => collection_parts(state, user_id, cid).await.ok(),
        // A show TMDB keeps no collection for may still be where a film
        // collection began; never long, since the page waits on it.
        None if kind == "tv" && !anilist_only => {
            let (owned, name) = (state.clone(), item.title.name.clone());
            let look =
                tokio::spawn(
                    async move { crate::franchise::collection_of_show(&owned, &name).await },
                );
            match tokio::time::timeout(FRANCHISE_WAIT, look).await {
                Ok(Ok(Some(cid))) => collection_parts(state, user_id, cid).await.ok(),
                _ => None,
            }
        }
        // AniList's related works, the franchise of a title TMDB lacks.
        None if anilist_only => {
            let mut parts = models::related(&raw, "related", 24);
            parts.sort_by_key(|p| p.year.unwrap_or(9999));
            crate::routes::search::annotate_library(state, user_id, &mut parts).await?;
            (!parts.is_empty()).then(|| json!({ "id": 0, "name": "Related", "parts": parts }))
        }
        None => None,
    };

    // An AniList-only title TMDB has since found: the page goes there.
    let moved = catalog::merged_into(&state.pool, title_id).await?;

    let next_up = if kind == "tv" {
        // A show kept with no episodes listed gets them behind the page, which
        // never waits for TMDB. The worker does the same for those not opened.
        if item.entry.is_some() {
            let (state, detail) = (state.clone(), raw.clone());
            tokio::spawn(async move {
                if let Err(e) = catalog::ensure_episodes(&state, title_id, Some(&detail)).await {
                    tracing::debug!(title_id, error = %e, "episodes not listed");
                }
            });
        }
        store::next_episode(&state.pool, user_id, title_id).await?
    } else {
        None
    };

    let history = store::history(&state.pool, user_id, title_id, &kind).await?;
    let others = store::others_with(&state.pool, user_id, title_id).await?;
    let coming = if kind == "tv" {
        catalog::coming(&state.pool, title_id).await?
    } else {
        None
    };

    Ok(Json(json!({
        "item": item,
        "history": history,
        "others": others,
        "external": external,
        "tagline": models::str_at(&raw, "tagline"),
        "age_rating": models::age_rating(&raw, state.tmdb.region()),
        "homepage": models::str_at(&raw, "homepage"),
        "cast": models::cast(&raw, 60),
        "crew": models::key_crew(&raw),
        "studios": models::studios(&raw),
        "facts": facts::facts(&raw, &item.title.name),
        "links": facts::links(&raw, &kind, &external),
        "coming": coming,
        "trailers": models::trailers(&raw),
        "providers": models::providers(&raw, state.tmdb.region()),
        "provider_region": state.tmdb.region(),
        "seasons": models::seasons(&raw),
        "recommendations": models::related(&raw, "recommendations", 18),
        "similar": models::related(&raw, "similar", 18),
        "collection": collection,
        "next_up": next_up,
        "ratings": if kind == "tv" {
            serde_json::to_value(
                crate::release::rating_units(&state.pool, user_id, title_id).await?,
            )?
        } else {
            json!([])
        },
        "moved_to": moved.map(|id| json!({ "id": id })),
        // Kept from AniList alone: no TMDB entry, so no cast, seasons or links.
        "anilist_only": anilist_only,
        // A book's authors, who are no TMDB people to open.
        "authors": raw.get("authors").cloned().unwrap_or(json!([])),
        "editions": raw.get("editions").cloned(),
    })))
}

/// How long a title page waits on TMDB to name a franchise's shows. The
/// lookup runs on without the page when it takes longer, so its answer is
/// cached for the next visit instead of being thrown away and asked again.
const FRANCHISE_WAIT: std::time::Duration = std::time::Duration::from_millis(700);

/// Films in the same franchise, and the shows by its name, in release order:
/// the watch order that is defensible without hand-maintained lists.
async fn collection_parts(state: &AppState, user_id: i64, collection_id: i64) -> AppResult<Value> {
    let raw = state
        .tmdb
        .get(
            &format!("/collection/{collection_id}"),
            &[],
            Duration::hours(24 * 7),
        )
        .await?;

    let parts: Vec<SearchItem> = raw
        .get("parts")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|p| SearchItem::from_value(p, Some("movie")))
                .collect()
        })
        .unwrap_or_default();

    // The shows of the same franchise, which TMDB never puts in a collection.
    let name = models::str_at(&raw, "name").unwrap_or_default();
    let owned = state.clone();
    let look = tokio::spawn(async move { crate::franchise::shows_of(&owned, &name).await });
    let mut shows = match tokio::time::timeout(FRANCHISE_WAIT, look).await {
        Ok(Ok(shows)) => shows,
        _ => Vec::new(),
    };
    shows.retain(|show| crate::franchise::fits(show, &parts));
    // A show joins by its name alone, so it must also be worth listing
    // anywhere: Heat (1995) found three unrelated shows called HEAT, with
    // two, seven and no votes. The films are TMDB's own word and stay.
    crate::routes::search::listed(state, user_id, &mut shows, "").await?;
    let mut parts = models::unique_items(parts.into_iter().chain(shows).collect());
    parts.sort_by_key(|p| p.year.unwrap_or(9999));
    crate::routes::search::annotate_library(state, user_id, &mut parts).await?;

    Ok(json!({
        "id": collection_id,
        "name": models::str_at(&raw, "name"),
        "overview": models::str_at(&raw, "overview"),
        "poster_path": models::str_at(&raw, "poster_path"),
        "backdrop_path": models::str_at(&raw, "backdrop_path"),
        "parts": parts,
    }))
}

/// Episodes of one season, merged with my watches, ratings and notes.
pub async fn season(
    viewer: Viewer,
    State(state): State<AppState>,
    Path((title_id, season)): Path<(i64, i64)>,
) -> AppResult<Json<Value>> {
    if catalog::get_title(&state.pool, title_id).await?.kind != "tv" {
        return Err(AppError::BadRequest("only shows have seasons".into()));
    }

    let (raw, episodes) = match catalog::primary(&state.pool, title_id).await? {
        Some(ExternalId::Tmdb { id: tmdb_id, .. }) => {
            let raw = state.tmdb.season(tmdb_id, season).await?;
            let episodes = models::episodes_of_season(&raw);
            catalog::upsert_episodes(&state.pool, title_id, &episodes).await?;
            (raw, episodes)
        }
        // From AniList, or kept without a provider: its episodes are stored.
        _ => (
            json!({}),
            catalog::stored_episodes(&state.pool, title_id, season).await?,
        ),
    };

    let states = store::season_states(&state.pool, viewer.user_id(), title_id, season).await?;

    let views: Vec<EpisodeView> = episodes
        .into_iter()
        .map(|info| {
            let found = states
                .iter()
                .find(|row| row.0 == info.season_number && row.1 == info.episode_number);
            let (rating, notes, count, at, undated, air_at) = match found {
                Some((_, _, r, n, c, at, u, air_at)) => (
                    *r,
                    n.clone(),
                    *c,
                    at.clone(),
                    u.unwrap_or(false),
                    air_at.clone(),
                ),
                None => (None, None, 0, None, false, None),
            };
            EpisodeView {
                info,
                air_at,
                watched: count > 0,
                watch_count: count,
                watched_at: at,
                undated,
                rating,
                notes,
            }
        })
        .collect();

    Ok(Json(json!({
        "season_number": season,
        "name": models::str_at(&raw, "name"),
        "overview": models::str_at(&raw, "overview"),
        "poster_path": models::str_at(&raw, "poster_path"),
        "air_date": models::str_at(&raw, "air_date"),
        "episodes": views,
    })))
}

/// A person, with their filmography marked up by what I have seen.
pub async fn person(
    viewer: Viewer,
    State(state): State<AppState>,
    Path(person_id): Path<i64>,
) -> AppResult<Json<Value>> {
    // Someone AniList knows: the same page, from AniList.
    if person_id < 0 {
        let (mut header, list) = crate::anilist::media::person(&state, -person_id).await?;
        // One card per title, with every part, as for anyone from TMDB: a
        // show can be listed once per character voiced, and as staff too.
        let mut merged: Vec<(SearchItem, &'static str, Vec<String>)> = Vec::new();
        for c in list {
            let roles = c.role.into_iter();
            match merged.iter_mut().find(|m| m.0.same_as(&c.item)) {
                Some(m) => {
                    for role in roles {
                        if !m.2.contains(&role) {
                            m.2.push(role);
                        }
                    }
                }
                None => merged.push((c.item, c.department, roles.collect())),
            }
        }
        let mut items: Vec<SearchItem> = merged.iter().map(|m| m.0.clone()).collect();
        crate::routes::search::annotate_library(&state, viewer.user_id(), &mut items).await?;
        let listable = crate::quality::listable(&state.pool, &items, "").await?;
        let mut credits: Vec<Value> = merged
            .into_iter()
            .zip(items)
            .zip(listable)
            .filter_map(|(pair, listable)| listable.then_some(pair))
            .map(|((_, department, roles), item)| {
                let role = (!roles.is_empty()).then(|| roles.join(" / "));
                json!({ "item": item, "department": department, "role": role,
                        "appearance": false })
            })
            .collect();
        credits.sort_by_key(|c| -c["item"]["year"].as_i64().unwrap_or(0));
        header["credits"] = json!(credits);
        return Ok(Json(header));
    }
    let raw = state.tmdb.person(person_id).await?;

    // (credit, roles, known): a title hardly anyone has rated is a bit part
    // or uncredited work, left out when there is better-known work to show.
    let mut credits_by_title: Vec<(Value, Vec<String>, bool)> = Vec::new();
    let mut seen: std::collections::HashMap<(String, Option<i64>), usize> = Default::default();
    for section in ["cast", "crew"] {
        let Some(list) = raw
            .get("combined_credits")
            .and_then(|c| c.get(section))
            .and_then(Value::as_array)
        else {
            continue;
        };

        for c in list {
            let kind = match models::str_at(c, "media_type") {
                Some(k) if k == "movie" || k == "tv" => k,
                _ => continue,
            };
            let Some(item) = SearchItem::from_value(c, Some(&kind)) else {
                continue;
            };
            let known = item.vote.is_some() || models::i64_at(c, "vote_count").unwrap_or(0) >= 5;
            let role = models::str_at(c, "character")
                .or_else(|| models::str_at(c, "job"))
                .filter(|r| !r.trim().is_empty());
            // What search would never show, a person's page does not either,
            // and nor does a part named for it.
            if crate::sift::adult(&item) || role.as_deref().is_some_and(crate::sift::explicit) {
                continue;
            }
            // One card per title: an actor who also produced it, or a talk
            // show visited three times, reads as one entry with every role.
            let key = (item.kind.clone(), item.tmdb_id);
            if let Some(&at) = seen.get(&key) {
                let merged = &mut credits_by_title[at];
                merged.2 |= known;
                if let Some(role) = role {
                    if !merged.1.contains(&role) {
                        merged.1.push(role);
                    }
                }
                continue;
            }
            seen.insert(key, credits_by_title.len());
            credits_by_title.push((
                json!({ "item": item, "department": section }),
                role.into_iter().collect(),
                known,
            ));
        }
    }
    // Bit parts drown a long list, but someone whose only work is new or
    // obscure still has that to show: an empty page says nothing.
    if credits_by_title.iter().any(|c| c.2) {
        credits_by_title.retain(|c| c.2);
    }
    let mut credits: Vec<Value> = credits_by_title
        .into_iter()
        .map(|(mut credit, roles, _)| {
            let genres: Vec<i64> = credit["item"]["genre_ids"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_i64)
                .collect();
            let appearance = is_appearance(credit["department"].as_str(), &roles, &genres);
            if let Some(obj) = credit.as_object_mut() {
                let role = (!roles.is_empty()).then(|| roles.join(" / "));
                obj.insert("role".into(), json!(role));
                obj.insert("appearance".into(), json!(appearance));
            }
            credit
        })
        .collect();

    // Newest first; undated credits (announced projects) sink to the bottom.
    credits.sort_by_key(|c| {
        -c.get("item")
            .and_then(|i| i.get("year"))
            .and_then(Value::as_i64)
            .unwrap_or(0)
    });
    credits.truncate(120);

    let mut items: Vec<SearchItem> = credits
        .iter()
        .filter_map(|c| serde_json::from_value(c.get("item").cloned()?).ok())
        .collect();
    crate::routes::search::annotate_library(&state, viewer.user_id(), &mut items).await?;
    // Only what search would list: no shorts, making-ofs or talk shows.
    let listable = crate::quality::listable(&state.pool, &items, "").await?;
    let mut kept = Vec::with_capacity(credits.len());
    for ((mut c, mut item), listable) in credits.into_iter().zip(items).zip(listable) {
        if !listable {
            continue;
        }
        item.overview = None;
        if let Some(obj) = c.as_object_mut() {
            obj.insert("item".into(), serde_json::to_value(item)?);
        }
        kept.push(c);
    }
    let credits = kept;

    // Someone with no photo borrows the poster of their best-known work.
    let stand_in = credits
        .iter()
        .filter(|c| c["appearance"] != json!(true))
        .filter_map(|c| {
            let poster = c["item"]["poster_path"].as_str()?;
            Some((c["item"]["vote_count"].as_i64().unwrap_or(0), poster))
        })
        .max_by_key(|(votes, _)| *votes)
        .map(|(_, poster)| poster.to_string());

    Ok(Json(json!({
        "id": person_id,
        "stand_in": stand_in,
        "name": models::str_at(&raw, "name"),
        "biography": models::str_at(&raw, "biography"),
        "profile_path": models::str_at(&raw, "profile_path"),
        "birthday": models::str_at(&raw, "birthday"),
        "deathday": models::str_at(&raw, "deathday"),
        "place_of_birth": models::str_at(&raw, "place_of_birth"),
        "known_for_department": models::str_at(&raw, "known_for_department"),
        "credits": credits,
    })))
}

/// TMDB's genres for talk shows, news and reality television.
const NOT_A_PART: [i64; 3] = [10767, 10763, 10764];
/// TMDB's documentary genre.
const DOCUMENTARY: i64 = 99;

/// Whether a credit is someone appearing as themselves rather than playing a
/// part or making the thing: "Self", "Himself", a talk show, a reality show,
/// or being in a documentary without a character. The person page shows
/// these apart, after the work, so a filmography leads with the work.
fn is_appearance(department: Option<&str>, roles: &[String], genres: &[i64]) -> bool {
    let as_themselves = !roles.is_empty()
        && roles.iter().all(|r| {
            let r = r.to_ascii_lowercase();
            r.starts_with("self") || r.starts_with("himself") || r.starts_with("herself")
        });
    if as_themselves {
        return true;
    }
    if department != Some("cast") {
        return false;
    }
    genres.iter().any(|g| NOT_A_PART.contains(g))
        || (genres.contains(&DOCUMENTARY) && roles.is_empty())
}

#[derive(Deserialize)]
pub struct DayBody {
    pub edge: crate::timeline::Edge,
    /// The new day, yyyy-mm-dd.
    pub day: String,
}

/// Move the day a title was started or finished: its page's dates, edited in
/// place. Answers the history as it is afterwards.
pub async fn move_day(
    auth: Auth,
    State(state): State<AppState>,
    Path(title_id): Path<i64>,
    Json(body): Json<DayBody>,
) -> AppResult<Json<Value>> {
    let row = catalog::get_title(&state.pool, title_id).await?;
    crate::timeline::move_edge(
        &state.pool,
        auth.user_id(),
        title_id,
        &row.kind,
        body.edge,
        &body.day,
    )
    .await?;
    let history = store::history(&state.pool, auth.user_id(), title_id, &row.kind).await?;
    Ok(Json(json!({ "history": history })))
}

#[derive(Deserialize)]
pub struct RewatchBody {
    /// When it was watched again; now when absent.
    pub watched_at: Option<String>,
    #[serde(default)]
    pub undated: bool,
}

/// Watched it again: a film gets another watch, a show another time through.
pub async fn rewatch(
    auth: Auth,
    State(state): State<AppState>,
    Path(title_id): Path<i64>,
    Json(body): Json<RewatchBody>,
) -> AppResult<Json<Value>> {
    let row = catalog::get_title(&state.pool, title_id).await?;
    if store::get_entry(&state.pool, auth.user_id(), title_id)
        .await?
        .is_none()
    {
        return Err(AppError::BadRequest("Add it to your library first.".into()));
    }
    let at = body
        .watched_at
        .unwrap_or_else(|| chrono::Utc::now().stamp());
    store::add_rewatch(
        &state.pool,
        auth.user_id(),
        title_id,
        &row.kind,
        &at,
        body.undated,
    )
    .await?;
    let history = store::history(&state.pool, auth.user_id(), title_id, &row.kind).await?;
    Ok(Json(json!({ "history": history })))
}

/// Take back the last time through, answering what it took for Undo.
pub async fn take_back_rewatch(
    auth: Auth,
    State(state): State<AppState>,
    Path(title_id): Path<i64>,
) -> AppResult<Json<Value>> {
    let row = catalog::get_title(&state.pool, title_id).await?;
    let Some(taken) =
        store::take_back_rewatch(&state.pool, auth.user_id(), title_id, &row.kind).await?
    else {
        return Err(AppError::BadRequest(
            "There is no rewatch to take back.".into(),
        ));
    };
    crate::release::reconcile(&state.pool, auth.user_id(), title_id).await?;
    let history = store::history(&state.pool, auth.user_id(), title_id, &row.kind).await?;
    Ok(Json(json!({ "history": history, "taken": taken })))
}

/// Undo of a taken-back rewatch.
pub async fn restore_rewatch(
    auth: Auth,
    State(state): State<AppState>,
    Path(title_id): Path<i64>,
    Json(taken): Json<store::TakenRewatch>,
) -> AppResult<Json<Value>> {
    let row = catalog::get_title(&state.pool, title_id).await?;
    if store::get_entry(&state.pool, auth.user_id(), title_id)
        .await?
        .is_none()
    {
        return Err(AppError::BadRequest("Add it to your library first.".into()));
    }
    store::restore_rewatch(&state.pool, auth.user_id(), title_id, &taken).await?;
    crate::release::reconcile(&state.pool, auth.user_id(), title_id).await?;
    let history = store::history(&state.pool, auth.user_id(), title_id, &row.kind).await?;
    Ok(Json(json!({ "history": history })))
}

#[derive(Deserialize)]
pub struct SeasonRatingBody {
    /// 0..100, or null to take the rating off.
    pub rating: Option<f64>,
    /// Where the part starts, when AniList splits the season; 1 otherwise.
    #[serde(default = "first")]
    pub first_episode: i64,
}

fn first() -> i64 {
    1
}

/// Rate a season (or one part of it). Only a season that has come out in
/// full can be rated: a rating is a verdict on the whole of it.
pub async fn rate_season(
    auth: Auth,
    State(state): State<AppState>,
    Path((title_id, season)): Path<(i64, i64)>,
    Json(body): Json<SeasonRatingBody>,
) -> AppResult<Json<Value>> {
    if catalog::get_title(&state.pool, title_id).await?.kind != "tv" {
        return Err(AppError::BadRequest(
            "only shows have seasons to rate".into(),
        ));
    }
    let units = crate::release::rating_units(&state.pool, auth.user_id(), title_id).await?;
    let Some(unit) = units
        .iter()
        .find(|u| u.season == season && u.first_episode == body.first_episode)
    else {
        return Err(AppError::NotFound("no such season".into()));
    };
    if body.rating.is_some() && !unit.rateable {
        return Err(AppError::BadRequest(
            "This season can be rated once all of it is out.".into(),
        ));
    }
    if let Some(r) = body.rating {
        if !(0.0..=100.0).contains(&r) {
            return Err(AppError::BadRequest("a rating is between 0 and 100".into()));
        }
    }
    crate::anilist::set_part_rating(
        &state.pool,
        auth.user_id(),
        title_id,
        season,
        body.first_episode,
        body.rating,
    )
    .await?;
    Ok(Json(json!({
        "ratings": crate::release::rating_units(&state.pool, auth.user_id(), title_id).await?
    })))
}

#[derive(Deserialize)]
pub struct ChaptersBody {
    /// How many chapters the book has; null forgets the count.
    pub chapters: Option<i64>,
}

/// Say how many chapters a book has. Open Library does not know, so its
/// readers do, and the count is the same for everyone reading it.
pub async fn set_chapters(
    _auth: Auth,
    State(state): State<AppState>,
    Path(title_id): Path<i64>,
    Json(body): Json<ChaptersBody>,
) -> AppResult<Json<Value>> {
    catalog::set_chapters(&state.pool, title_id, body.chapters).await?;
    let row = catalog::get_title(&state.pool, title_id).await?;
    Ok(Json(json!({ "chapters": row.episode_count })))
}

/// What a title was made from and what was made from it: a book's films
/// and shows, a film's book, a manga's anime.
pub async fn adaptations(
    viewer: Viewer,
    State(state): State<AppState>,
    Path(title_id): Path<i64>,
) -> AppResult<Json<Value>> {
    let mut found = crate::adaptations::of(&state, title_id).await?;
    crate::routes::search::annotate_library(&state, viewer.user_id(), &mut found.based_on).await?;
    crate::routes::search::annotate_library(&state, viewer.user_id(), &mut found.adapted_as)
        .await?;
    Ok(Json(json!(found)))
}

/// The rest of an anime's franchise from AniList: sequels, prequels, side
/// stories and films, for any title AniList knows, Redline's film included.
/// Asked apart from the page so the page never waits on AniList; empty when
/// AniList is not reached.
pub async fn related(
    viewer: Viewer,
    State(state): State<AppState>,
    Path(title_id): Path<i64>,
) -> AppResult<Json<Value>> {
    let externals = catalog::externals(&state.pool, title_id).await?;
    let media_id = match state.config.anilist {
        Some(_) => crate::anilist::anilist_for_title(&state.pool, &externals).await?,
        None => None,
    };
    let Some(media_id) = media_id else {
        return Ok(Json(json!({ "results": [] })));
    };
    let found = match crate::anilist::media::related(&state, media_id).await {
        Ok(found) => found,
        Err(e) => {
            tracing::info!(title_id, error = %e, "related not read from AniList");
            Vec::new()
        }
    };
    let this = SearchItem {
        kind: catalog::get_title(&state.pool, title_id).await?.kind,
        tmdb_id: externals.tmdb.as_ref().map(|t| t.id),
        anilist_id: Some(media_id),
        ..SearchItem::default()
    };
    // A show's seasons are separate anime on AniList and one show on TMDB,
    // so each title comes once, under the first relation that names it.
    let mut items: Vec<SearchItem> = Vec::new();
    let mut relations: Vec<String> = Vec::new();
    for (relation, value) in found {
        let Some(item) = SearchItem::from_value(&value, None) else {
            continue;
        };
        if item.same_as(&this) || crate::sift::adult(&item) {
            continue;
        }
        if items.iter().any(|i| i.same_as(&item)) || items.len() >= 24 {
            continue;
        }
        items.push(item);
        relations.push(relation);
    }
    crate::routes::search::annotate_library(&state, viewer.user_id(), &mut items).await?;
    let mut results: Vec<(Option<i32>, Value)> = items
        .into_iter()
        .zip(relations)
        .map(|(item, relation)| {
            let year = item.year;
            let mut v = json!(item);
            v["relation"] = json!(relation);
            (year, v)
        })
        .collect();
    results.sort_by_key(|(year, _)| year.unwrap_or(9999));
    Ok(Json(json!({
        "results": results.into_iter().map(|(_, v)| v).collect::<Vec<_>>()
    })))
}

#[derive(Deserialize)]
pub struct LinkBody {
    /// The other title, by Frog's id.
    pub title_id: i64,
}

/// Link a book or manga to a film or show by hand.
pub async fn link_adaptation(
    auth: Auth,
    State(state): State<AppState>,
    Path(title_id): Path<i64>,
    Json(body): Json<LinkBody>,
) -> AppResult<Json<Value>> {
    crate::adaptations::link_titles(&state.pool, title_id, body.title_id).await?;
    adaptations(Viewer(Some(auth)), State(state), Path(title_id)).await
}

#[derive(Deserialize)]
pub struct UnlinkQuery {
    /// The card's provider and its id there (`tmdb` and `movie/671`).
    pub provider: String,
    pub key: String,
}

/// Take a link away from a title's page, for everyone. It stays away.
pub async fn unlink_adaptation(
    auth: Auth,
    State(state): State<AppState>,
    Path(title_id): Path<i64>,
    Query(q): Query<UnlinkQuery>,
) -> AppResult<Json<Value>> {
    let other = ExternalId::parse(&q.provider, &q.key)
        .ok_or_else(|| AppError::BadRequest("no such title".into()))?;
    crate::adaptations::unlink_card(&state.pool, title_id, &other).await?;
    adaptations(Viewer(Some(auth)), State(state), Path(title_id)).await
}

#[derive(Deserialize)]
pub struct MoreQuery {
    pub page: Option<u32>,
}

/// More like a title, a page at a time, each marked when it is in the library.
pub async fn more(
    viewer: Viewer,
    State(state): State<AppState>,
    Path(title_id): Path<i64>,
    Query(q): Query<MoreQuery>,
) -> AppResult<Json<Value>> {
    let (name, mut items, next) =
        crate::home::more_like(&state, title_id, q.page.unwrap_or(1)).await?;
    crate::routes::search::listed(&state, viewer.user_id(), &mut items, "").await?;
    Ok(Json(json!({
        "seed": { "id": title_id, "name": name },
        "items": items,
        "next_page": next,
    })))
}

#[cfg(test)]
mod tests {
    use super::is_appearance;

    #[test]
    fn talk_shows_and_playing_yourself_are_appearances_and_parts_are_not() {
        let r = |s: &str| vec![s.to_string()];
        assert!(is_appearance(Some("cast"), &r("Self - Guest"), &[35]));
        assert!(
            is_appearance(Some("cast"), &r("Guest"), &[10767]),
            "a talk show"
        );
        assert!(
            is_appearance(Some("cast"), &[], &[99]),
            "a documentary, no part"
        );
        assert!(
            !is_appearance(Some("cast"), &r("Narrator"), &[99]),
            "a documentary's narrator"
        );
        assert!(!is_appearance(Some("cast"), &r("Walter White"), &[18]));
        assert!(
            !is_appearance(Some("crew"), &r("Producer"), &[10767]),
            "making one is work"
        );
    }
}
