use crate::clock::Stamp;
use axum::extract::{Path, Query, State};
use axum::Json;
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
    pub notes: Option<String>,
    /// When the latest watch was, so taking back an untick restores it.
    pub watched_at: Option<String>,
    pub undated: bool,
    /// The moment it comes out, when AniList or TVmaze knows the time.
    pub air_at: Option<String>,
}

/// A title as a provider's address names it: `movie/550` and `tv/1399` are
/// TMDB's, `anilist/21` AniList's, `openlibrary/82563` Open Library's
/// work `OL82563W`, `hardcover/382620` Hardcover's book,
/// `hardcover-series/4794` its comic series, `metron/5537` Metron's. `tv/-21` is how an AniList-only title was
/// addressed before Frog had ids of its own, and still finds it.
pub fn provider_address(kind: &str, id: i64) -> AppResult<ExternalId> {
    match kind {
        "movie" | "tv" if id > 0 => Ok(ExternalId::tmdb(kind, id)),
        "movie" | "tv" if id < 0 => Ok(ExternalId::AniList(-id)),
        "anilist" if id > 0 => Ok(ExternalId::AniList(id)),
        "openlibrary" if id > 0 => Ok(ExternalId::OpenLibrary(id)),
        "hardcover" if id > 0 => Ok(ExternalId::Hardcover(id)),
        "hardcover-series" if id > 0 => Ok(ExternalId::HardcoverSeries(id)),
        "metron" if id > 0 => Ok(ExternalId::Metron(id)),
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
    // A comic's volume is read in its comic, never on a page of its own.
    if let ExternalId::Hardcover(book) = address {
        if catalog::find(&state.pool, &address).await?.is_none() {
            if let Some(comic) = crate::volumes::comic_opened(state, book).await? {
                return Ok((comic, None));
            }
        }
    }
    let (title_id, detail) = catalog::ensure(state, &address).await?;
    Ok((title_id, Some(detail)))
}

/// A title page reached by a provider's address. The answer carries Frog's
/// id, which the page then uses as its own address.
///
/// A crawler that runs the page's scripts only gets a title Frog has. Each
/// title's page links to others by their provider's address, and opening one
/// adds it: following those, crawlers had added 11,000 titles in one day
/// (2026-12-26) that nobody had looked for.
pub async fn detail(
    viewer: Viewer,
    State(state): State<AppState>,
    headers: axum::http::HeaderMap,
    Path((kind, id)): Path<(String, i64)>,
) -> AppResult<Json<Value>> {
    if !viewer.signed_in()
        && crate::seo::crawler(&headers)
        && catalog::kept_at(&state.pool, &provider_address(&kind, id)?)
            .await?
            .is_none()
    {
        return Err(AppError::NotFound("no such title".into()));
    }
    let (title_id, read) = by_address(&state, &kind, id).await?;
    detail_of(&state, viewer.user_id(), title_id, read, &headers).await
}

/// One request per title page. Everything the page draws above the fold comes
/// back here; seasons are fetched lazily as they are opened.
pub async fn detail_by_id(
    viewer: Viewer,
    State(state): State<AppState>,
    headers: axum::http::HeaderMap,
    Path(title_id): Path<i64>,
) -> AppResult<Json<Value>> {
    detail_of(&state, viewer.user_id(), title_id, None, &headers).await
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
pub async fn detail_for(
    state: &AppState,
    user_id: i64,
    title_id: i64,
    headers: &axum::http::HeaderMap,
) -> AppResult<Json<Value>> {
    detail_of(state, user_id, title_id, None, headers).await
}

async fn detail_of(
    state: &AppState,
    user_id: i64,
    title_id: i64,
    read: Option<Value>,
    headers: &axum::http::HeaderMap,
) -> AppResult<Json<Value>> {
    let (row, raw) = match read {
        Some(raw) => (catalog::get_title(&state.pool, title_id).await?, raw),
        None => catalog::load(state, title_id).await?,
    };
    let kind = row.kind.clone();
    let external = catalog::externals(&state.pool, title_id).await?;
    let anilist_only = external.primary == Some("anilist");
    // Where to watch and the age rating are the viewer's country's. An
    // AniList-only title's links are kept under the instance's, for everyone.
    let region = if anilist_only {
        state.tmdb.region().to_string()
    } else {
        crate::region::of(state, user_id, headers).await
    };
    let item = store::build_item(&state.pool, user_id, row).await?;

    // Where it sits in its franchise, with the page, so the card draws with
    // everything else and nothing moves when it comes. A fault here never
    // costs the page: the card asks again on its own.
    let watch_order = match crate::watch_order::build::for_page(state, user_id, title_id).await {
        Ok(order) => order,
        Err(e) => {
            tracing::debug!(title_id, error = %e, "watch order left out of the page");
            Value::Null
        }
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

    // A season AniList tells as several (Frieren's one TMDB season is its
    // first two), for the page's season tabs.
    let season_parts = if kind == "tv" {
        let counts: Vec<(i64, i64)> = models::seasons(&raw)
            .iter()
            .map(|s| (s.season_number, s.episode_count))
            .collect();
        crate::watch_order::parts::of_show(&state.pool, title_id, &counts).await?
    } else {
        Vec::new()
    };

    // Light novels are listed in Books and tied to what they belong to, so
    // only another light novel recommends them.
    let light_novel = item.title.light_novel;
    let alike = |key: &str| {
        let mut list = models::related(&raw, key, 18);
        list.retain(|i| light_novel || i.format.as_deref() != Some(crate::quality::NOVEL));
        list
    };

    Ok(Json(json!({
        "item": item,
        "history": history,
        "others": others,
        "external": external,
        "tagline": models::str_at(&raw, "tagline"),
        "age_rating": models::age_rating(&raw, &region),
        "homepage": models::str_at(&raw, "homepage"),
        "cast": models::cast(&raw, 60),
        "crew": models::key_crew(&raw),
        "studios": models::studios(&raw),
        "facts": facts::facts(&raw, &item.title.name),
        "links": facts::links(&raw, &kind, &external),
        "coming": coming,
        "trailers": models::trailers(&raw),
        "providers": models::providers(&raw, &region),
        "provider_region": region,
        "seasons": models::seasons(&raw),
        "season_parts": season_parts,
        "recommendations": alike("recommendations"),
        "similar": alike("similar"),
        "watch_order": watch_order,
        "next_up": next_up,
        "ratings": if kind == "tv" {
            serde_json::to_value(
                crate::release::rating_units(&state.pool, user_id, title_id, &season_parts).await?,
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
        // A comic's publisher, imprint, format and run, from Metron.
        "publisher": raw.get("publisher").cloned(),
        "imprint": raw.get("imprint").cloned(),
        "series_type": raw.get("series_type").cloned(),
        "year_began": raw.get("year_began").cloned(),
        "year_end": raw.get("year_end").cloned(),
    })))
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

    let states: std::collections::HashMap<(i64, i64), store::EpisodeStateRow> =
        store::season_states(&state.pool, viewer.user_id(), title_id, season)
            .await?
            .into_iter()
            .map(|row| ((row.0, row.1), row))
            .collect();

    let views: Vec<EpisodeView> = episodes
        .into_iter()
        .map(|info| {
            let found = states.get(&(info.season_number, info.episode_number));
            let (notes, count, at, undated, air_at) = match found {
                Some((_, _, n, c, at, u, air_at)) => (
                    n.clone(),
                    *c,
                    at.clone(),
                    u.unwrap_or(false),
                    air_at.clone(),
                ),
                None => (None, 0, None, false, None),
            };
            EpisodeView {
                info,
                air_at,
                watched: count > 0,
                watch_count: count,
                watched_at: at,
                undated,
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
    let parts = crate::watch_order::parts::of_show(&state.pool, title_id, &[]).await?;
    let units = crate::release::rating_units(&state.pool, auth.user_id(), title_id, &parts).await?;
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
        "ratings":
            crate::release::rating_units(&state.pool, auth.user_id(), title_id, &parts).await?
    })))
}

/// A book's chapters and pages are one count for everyone, and a new count
/// moves every reader's place in it: one account could set every reader of
/// every book back to the start. So a member counts a book only while nobody
/// else is in it; after that it takes a moderator.
async fn may_recount(state: &AppState, auth: &Auth, title_id: i64) -> AppResult<()> {
    if auth.role() >= crate::auth::Role::Moderator
        || !catalog::read_by_others(&state.pool, title_id, auth.user_id()).await?
    {
        return Ok(());
    }
    Err(AppError::Forbidden(
        "Other people are reading this book, so only a moderator can change its length.".into(),
    ))
}

#[derive(Deserialize)]
pub struct ChaptersBody {
    /// How many chapters the book has; null forgets the count.
    pub chapters: Option<i64>,
}

/// Say how many chapters a book has. Open Library does not know, so its
/// readers do, and the count is the same for everyone reading it.
pub async fn set_chapters(
    auth: Auth,
    State(state): State<AppState>,
    Path(title_id): Path<i64>,
    Json(body): Json<ChaptersBody>,
) -> AppResult<Json<Value>> {
    may_recount(&state, &auth, title_id).await?;
    catalog::set_chapters(&state.pool, title_id, body.chapters).await?;
    let row = catalog::get_title(&state.pool, title_id).await?;
    Ok(Json(json!({ "chapters": row.episode_count })))
}

#[derive(Deserialize)]
pub struct PagesBody {
    pub pages: i64,
}

/// Say how many pages a book has, for one that came without a length.
pub async fn set_pages(
    auth: Auth,
    State(state): State<AppState>,
    Path(title_id): Path<i64>,
    Json(body): Json<PagesBody>,
) -> AppResult<Json<Value>> {
    may_recount(&state, &auth, title_id).await?;
    catalog::set_pages(&state.pool, title_id, body.pages).await?;
    Ok(Json(json!({ "pages": body.pages })))
}

/// How many other accounts here keep a title, watch it now and have finished it.
pub async fn keepers(
    viewer: Viewer,
    State(state): State<AppState>,
    Path(title_id): Path<i64>,
) -> AppResult<Json<Value>> {
    Ok(Json(json!(
        crate::keepers::count(&state.pool, viewer.user_id(), title_id).await?
    )))
}

/// A manga's volumes, each with its own cover, as sets: the plain volumes
/// and each other printing (`volumes`). Its own request, so the page never
/// waits for Hardcover; `pending` says to ask again.
pub async fn volumes(
    viewer: Viewer,
    State(state): State<AppState>,
    Path(title_id): Path<i64>,
) -> AppResult<Json<Value>> {
    let found = crate::volumes::of(&state, title_id, viewer.user_id()).await?;
    Ok(Json(json!(found)))
}

#[derive(Debug, Deserialize)]
pub struct EditionBody {
    edition: i64,
}

/// Follow a manga in one of its printings, or in its own volumes (0).
pub async fn follow_edition(
    auth: Auth,
    State(state): State<AppState>,
    Path(title_id): Path<i64>,
    Json(body): Json<EditionBody>,
) -> AppResult<Json<Value>> {
    crate::volumes::follow(&state, auth.user_id(), title_id, body.edition).await?;
    Ok(Json(json!({ "edition": body.edition })))
}

/// Tick a volume of a manga, or take it back: the title as it stands then,
/// and as it was (`before`, nothing for one that was not in the library), so
/// undo puts back every field.
pub async fn tick_volume(
    auth: Auth,
    State(state): State<AppState>,
    Path(title_id): Path<i64>,
    Json(press): Json<crate::volumes::Press>,
) -> AppResult<Json<Value>> {
    let me = auth.user_id();
    let before = crate::bulk::held(&state.pool, me, &[title_id]).await?;
    crate::volumes::tick(&state, me, title_id, press).await?;
    let row = catalog::get_title(&state.pool, title_id).await?;
    let item = store::build_item(&state.pool, me, row).await?;
    Ok(Json(json!({ "item": item, "before": before })))
}

/// A comic's issues in reading order.
pub async fn issues(
    _viewer: Viewer,
    State(state): State<AppState>,
    Path(title_id): Path<i64>,
) -> AppResult<Json<Value>> {
    Ok(Json(crate::comics::page_issues(&state, title_id).await?))
}

/// A comic's universe and its series in reading order.
pub async fn universe(
    _viewer: Viewer,
    State(state): State<AppState>,
    Path(title_id): Path<i64>,
) -> AppResult<Json<Value>> {
    Ok(Json(crate::metron::page_universe(&state, title_id).await?))
}

/// A show's seasons with every episode's score: the ratings grid and the
/// season rows, with the viewer's own watches when signed in.
pub async fn episode_scores(
    viewer: Viewer,
    State(state): State<AppState>,
    Path(title_id): Path<i64>,
) -> AppResult<Json<Value>> {
    let seasons = crate::keepers::seasons(&state.pool, viewer.user_id(), title_id).await?;
    Ok(Json(json!({ "seasons": seasons })))
}

/// The awards a film or a show won or was nominated for. Asked apart from
/// the page, which never waits for Wikidata.
pub async fn awards(
    _viewer: Viewer,
    State(state): State<AppState>,
    Path(title_id): Path<i64>,
) -> AppResult<Json<Value>> {
    Ok(Json(crate::accolades::of_title(&state, title_id).await?))
}

/// The awards a person won or was nominated for, each with its work. Only
/// TMDB's people: AniList's and authors have ids below zero.
pub async fn person_awards(
    _viewer: Viewer,
    State(state): State<AppState>,
    Path(person_id): Path<i64>,
) -> AppResult<Json<Value>> {
    if person_id <= 0 {
        return Ok(Json(json!({ "awards": [] })));
    }
    let subject = crate::accolades::Subject::Person(person_id);
    Ok(Json(crate::accolades::of(&state, subject).await?))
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
    crate::routes::search::annotate_library(&state, viewer.user_id(), &mut found.light_novels)
        .await?;
    crate::routes::search::annotate_library(&state, viewer.user_id(), &mut found.manga).await?;
    Ok(Json(json!(found)))
}

/// A title's watch order: its franchise in order with the viewer's status on
/// each, what is up next, and its Related links. Kept, never worked out
/// here: `pending` while the worker has it.
pub async fn watch_order(
    viewer: Viewer,
    State(state): State<AppState>,
    Path(title_id): Path<i64>,
) -> AppResult<Json<Value>> {
    Ok(Json(
        crate::watch_order::build::for_page(&state, viewer.user_id(), title_id).await?,
    ))
}

/// The orders a show could be watched in besides TMDB's own (a DVD order,
/// a production order), each with its episodes by TMDB's numbers.
pub async fn episode_orders(
    _: Viewer,
    State(state): State<AppState>,
    Path(title_id): Path<i64>,
) -> AppResult<Json<Value>> {
    let Some(ExternalId::Tmdb { kind, id }) = catalog::primary(&state.pool, title_id).await? else {
        return Ok(Json(json!({ "orders": [] })));
    };
    if kind != "tv" {
        return Ok(Json(json!({ "orders": [] })));
    }
    Ok(Json(json!({
        "orders": crate::tmdb::episode_groups::orders(&state, id).await?
    })))
}

/// One of those orders: its parts and their episodes.
pub async fn episode_order(
    viewer: Viewer,
    State(state): State<AppState>,
    Path((title_id, group)): Path<(i64, String)>,
) -> AppResult<Json<Value>> {
    let Some(ExternalId::Tmdb { kind, id }) = catalog::primary(&state.pool, title_id).await? else {
        return Err(AppError::NotFound("no such order".into()));
    };
    if kind != "tv" {
        return Err(AppError::NotFound("no such order".into()));
    }
    let mut order = crate::tmdb::episode_groups::order(&state, id, &group).await?;
    let seen = store::watched_pairs(&state.pool, viewer.user_id(), title_id).await?;
    for part in order["parts"].as_array_mut().into_iter().flatten() {
        for e in part["episodes"].as_array_mut().into_iter().flatten() {
            let at = (
                e["season"].as_i64().unwrap_or(-1),
                e["episode"].as_i64().unwrap_or(-1),
            );
            e["watched"] = json!(seen.contains(&at));
        }
    }
    Ok(Json(order))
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
