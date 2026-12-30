//! The catalog: every film and show Frog knows, shared by every account.
//!
//! A title is Frog's own row and its id, `title.id`, is what everything
//! personal points at. Which providers know a title, and as what, is
//! `title_external`: a TMDB title is `tmdb movie/550`, an anime TMDB lacks is
//! `anilist 21`, a book is Open Library's work `openlibrary OL82563W`, and
//! TMDB's IMDb id comes along as `imdb tt0113277`, a book's ISBNs as
//! `isbn 9780747532699`. One of a
//! title's providers is primary and supplies its metadata; a title can also
//! have none.
//!
//! - One provider id never names two titles (it is the table's key), and
//!   `link` refuses to move one silently.
//! - A provider that no longer has a title only marks it `gone_at`; the title
//!   and everyone's history stay.
//! - Two titles found to be one are merged per account by
//!   `store::move_title_data`, which points the old title at the new one with
//!   `merged_into` once nobody keeps it. `find` follows that, so the old
//!   title's provider ids keep resolving, to the survivor.
//!
//! `docs/CATALOG-IDENTITY.md` has the reasoning.

use crate::clock::Stamp;
use chrono::Utc;
use serde::Serialize;
use serde_json::{json, Value};
use sqlx::{FromRow, SqliteConnection, SqlitePool};

use crate::error::{AppError, AppResult};
use crate::palette::{self, Palette};
use crate::state::AppState;
use crate::text;
use crate::tmdb::models::{self, EpisodeInfo, TitleCore};

/// How many `merged_into` steps `find` follows before giving up on a cycle.
const MAX_MERGE_HOPS: usize = 8;

/// A title as one provider knows it.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum ExternalId {
    /// TMDB's ids are unique per kind only.
    Tmdb {
        kind: String,
        id: i64,
    },
    AniList(i64),
    Imdb(String),
    /// An Open Library work, by the number in its key (`OL82563W` is 82563).
    OpenLibrary(i64),
    /// A Hardcover book, by its id: a book's provider when this Frog has
    /// Hardcover's key and found it there.
    Hardcover(i64),
    /// A comic Hardcover keeps as a series of volumes and Metron lacks
    /// (Tintin), by the series' id: `hardcover`'s too, keyed `series/4794`.
    HardcoverSeries(i64),
    /// A comic series on Metron, by its id: every comic's provider.
    Metron(i64),
    /// An ISBN-13, for finding a book an import names that way.
    Isbn(String),
}

impl ExternalId {
    pub fn tmdb(kind: &str, id: i64) -> Self {
        ExternalId::Tmdb {
            kind: kind.to_string(),
            id,
        }
    }

    pub fn provider(&self) -> &'static str {
        match self {
            ExternalId::Tmdb { .. } => "tmdb",
            ExternalId::AniList(_) => "anilist",
            ExternalId::Imdb(_) => "imdb",
            ExternalId::OpenLibrary(_) => "openlibrary",
            ExternalId::Hardcover(_) | ExternalId::HardcoverSeries(_) => "hardcover",
            ExternalId::Metron(_) => "metron",
            ExternalId::Isbn(_) => "isbn",
        }
    }

    /// The id as `title_external.external_id` holds it.
    pub fn key(&self) -> String {
        match self {
            ExternalId::Tmdb { kind, id } => format!("{kind}/{id}"),
            ExternalId::AniList(id) => id.to_string(),
            ExternalId::Imdb(id) => id.clone(),
            ExternalId::OpenLibrary(id) => format!("OL{id}W"),
            ExternalId::Hardcover(id) => id.to_string(),
            ExternalId::HardcoverSeries(id) => format!("series/{id}"),
            ExternalId::Metron(id) => id.to_string(),
            ExternalId::Isbn(isbn) => isbn.clone(),
        }
    }

    pub fn parse(provider: &str, key: &str) -> Option<Self> {
        match provider {
            "tmdb" => {
                let (kind, id) = key.split_once('/')?;
                (kind == "movie" || kind == "tv").then_some(())?;
                Some(ExternalId::tmdb(kind, id.parse().ok().filter(|n| *n > 0)?))
            }
            "anilist" => Some(ExternalId::AniList(
                key.parse().ok().filter(|n: &i64| *n > 0)?,
            )),
            "imdb" => key
                .starts_with("tt")
                .then(|| ExternalId::Imdb(key.to_string())),
            "openlibrary" => Some(ExternalId::OpenLibrary(
                key.strip_prefix("OL")?
                    .strip_suffix('W')?
                    .parse()
                    .ok()
                    .filter(|n: &i64| *n > 0)?,
            )),
            "hardcover" if key.starts_with("series/") => Some(ExternalId::HardcoverSeries(
                key.strip_prefix("series/")?
                    .parse()
                    .ok()
                    .filter(|n: &i64| *n > 0)?,
            )),
            "hardcover" => Some(ExternalId::Hardcover(
                key.parse().ok().filter(|n: &i64| *n > 0)?,
            )),
            "metron" => Some(ExternalId::Metron(
                key.parse().ok().filter(|n: &i64| *n > 0)?,
            )),
            "isbn" => crate::openlibrary::isbn13(key).map(ExternalId::Isbn),
            _ => None,
        }
    }

    /// The TMDB id, when this is one.
    pub fn tmdb_id(&self) -> Option<i64> {
        match self {
            ExternalId::Tmdb { id, .. } => Some(*id),
            _ => None,
        }
    }
}

/// Every provider id of a title, as the API and backups give them:
/// `{ "tmdb": { "kind": "tv", "id": 1399 }, "anilist": [21], "imdb": ["tt…"] }`.
/// AniList and IMDb are lists: a title merged from others answers to theirs.
#[derive(Debug, Default, Clone, Serialize, PartialEq)]
pub struct Externals {
    pub tmdb: Option<TmdbRef>,
    pub anilist: Vec<i64>,
    pub imdb: Vec<String>,
    /// Open Library's works, by the number in their key.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub openlibrary: Vec<i64>,
    /// Hardcover's books, by their id.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub hardcover: Vec<i64>,
    /// Hardcover's comic series, by their id.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub hardcover_series: Vec<i64>,
    /// Metron's comic series, by their id.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub metron: Vec<i64>,
    /// The provider the metadata comes from: "tmdb", "anilist",
    /// "openlibrary", "hardcover", "metron", or none.
    pub primary: Option<&'static str>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct TmdbRef {
    pub kind: String,
    pub id: i64,
}

impl Externals {
    fn add(&mut self, id: ExternalId, primary: bool) {
        if primary {
            self.primary = Some(id.provider());
        }
        match id {
            // A title has one TMDB entry; a merged one's own stays its own.
            ExternalId::Tmdb { kind, id } if self.tmdb.is_none() || primary => {
                self.tmdb = Some(TmdbRef { kind, id })
            }
            ExternalId::Tmdb { .. } => {}
            ExternalId::AniList(id) if !self.anilist.contains(&id) => self.anilist.push(id),
            ExternalId::AniList(_) => {}
            ExternalId::Imdb(id) if !self.imdb.contains(&id) => self.imdb.push(id),
            ExternalId::Imdb(_) => {}
            ExternalId::OpenLibrary(id) if !self.openlibrary.contains(&id) => {
                self.openlibrary.push(id)
            }
            ExternalId::OpenLibrary(_) => {}
            ExternalId::Hardcover(id) if !self.hardcover.contains(&id) => self.hardcover.push(id),
            ExternalId::Hardcover(_) => {}
            ExternalId::HardcoverSeries(id) if !self.hardcover_series.contains(&id) => {
                self.hardcover_series.push(id)
            }
            ExternalId::HardcoverSeries(_) => {}
            ExternalId::Metron(id) if !self.metron.contains(&id) => self.metron.push(id),
            ExternalId::Metron(_) => {}
            // Only for finding a book; nothing shows them.
            ExternalId::Isbn(_) => {}
        }
    }
}

// --- identity -----------------------------------------------------------------

/// The title a provider id names, following merges to the title that took
/// its place.
pub async fn find(pool: &SqlitePool, id: &ExternalId) -> AppResult<Option<i64>> {
    let Some(mut title) = find_exact(pool, id).await? else {
        return Ok(None);
    };
    for _ in 0..MAX_MERGE_HOPS {
        let (next,): (Option<i64>,) = sqlx::query_as("SELECT merged_into FROM title WHERE id = ?")
            .bind(title)
            .fetch_one(pool)
            .await?;
        match next {
            Some(n) if n != title => title = n,
            _ => break,
        }
    }
    Ok(Some(title))
}

/// The title kept for a provider's address (`/title/{kind}/{id}`), if Frog has
/// it: by that id, or for an AniList one by the TMDB title it is mapped to.
/// Nothing is fetched or added.
pub async fn kept_at(pool: &SqlitePool, id: &ExternalId) -> AppResult<Option<i64>> {
    if let Some(title) = find(pool, id).await? {
        return Ok(Some(title));
    }
    let ExternalId::AniList(media) = id else {
        return Ok(None);
    };
    match crate::anilist::tmdb_of(pool, *media).await? {
        Some((kind, tmdb)) => find(pool, &ExternalId::tmdb(&kind, tmdb)).await,
        None => Ok(None),
    }
}

/// The title a provider id is linked to, merged or not.
pub async fn find_exact(pool: &SqlitePool, id: &ExternalId) -> AppResult<Option<i64>> {
    let row: Option<(i64,)> = sqlx::query_as(
        "SELECT title_id FROM title_external WHERE provider = ? AND external_id = ?",
    )
    .bind(id.provider())
    .bind(id.key())
    .fetch_optional(pool)
    .await?;
    Ok(row.map(|r| r.0))
}

/// The provider a title's metadata comes from.
pub async fn primary(pool: &SqlitePool, title_id: i64) -> AppResult<Option<ExternalId>> {
    let row: Option<(String, String)> = sqlx::query_as(
        "SELECT provider, external_id FROM title_external WHERE title_id = ? AND is_primary = 1",
    )
    .bind(title_id)
    .fetch_optional(pool)
    .await?;
    Ok(row.and_then(|(p, k)| ExternalId::parse(&p, &k)))
}

/// Every provider id a title answers to: its own, then those of titles
/// merged into it.
pub async fn externals(pool: &SqlitePool, title_id: i64) -> AppResult<Externals> {
    let rows: Vec<(String, String, bool, bool)> = sqlx::query_as(
        "SELECT x.provider, x.external_id, x.is_primary, x.title_id = ?1
           FROM title_external x
          WHERE x.title_id = ?1
             OR x.title_id IN (SELECT id FROM title WHERE merged_into = ?1)
          ORDER BY x.title_id = ?1 DESC, x.is_primary DESC, x.added_at",
    )
    .bind(title_id)
    .fetch_all(pool)
    .await?;
    let mut out = Externals::default();
    for (provider, key, is_primary, own) in rows {
        if let Some(id) = ExternalId::parse(&provider, &key) {
            out.add(id, is_primary && own);
        }
    }
    Ok(out)
}

/// `externals` for every title in one library, read once: asked title by
/// title, a large library's export never finished.
pub async fn library_externals(
    pool: &SqlitePool,
    user_id: i64,
) -> AppResult<std::collections::HashMap<i64, Externals>> {
    let rows: Vec<(i64, String, String, bool, bool)> = sqlx::query_as(
        "SELECT title_id, provider, external_id, is_primary, own FROM (
            SELECT l.title_id, x.provider, x.external_id, x.is_primary, 1 AS own, x.added_at,
                   x.rowid AS seq
              FROM library_entry l
              JOIN title_external x ON x.title_id = l.title_id
             WHERE l.user_id = ?1
            UNION ALL
            SELECT l.title_id, x.provider, x.external_id, x.is_primary, 0, x.added_at, x.rowid
              FROM library_entry l
              JOIN title m ON m.merged_into = l.title_id
              JOIN title_external x ON x.title_id = m.id
             WHERE l.user_id = ?1)
          ORDER BY title_id, own DESC, is_primary DESC, added_at, seq",
    )
    .bind(user_id)
    .fetch_all(pool)
    .await?;
    let mut out: std::collections::HashMap<i64, Externals> = Default::default();
    for (title_id, provider, key, is_primary, own) in rows {
        if let Some(id) = ExternalId::parse(&provider, &key) {
            out.entry(title_id).or_default().add(id, is_primary && own);
        }
    }
    Ok(out)
}

/// Say that `id` names `title_id`. Linking what is already linked to the same
/// title only clears `gone_at`; a provider id that names another title is
/// refused, never moved. A primary link is refused when the title already
/// has a different primary.
async fn link(
    conn: &mut SqliteConnection,
    title_id: i64,
    id: &ExternalId,
    primary: bool,
) -> AppResult<()> {
    let existing: Option<(i64, bool)> = sqlx::query_as(
        "SELECT title_id, is_primary FROM title_external WHERE provider = ? AND external_id = ?",
    )
    .bind(id.provider())
    .bind(id.key())
    .fetch_optional(&mut *conn)
    .await?;
    match existing {
        Some((owner, _)) if owner != title_id => {
            return Err(AppError::Conflict(format!(
                "{} {} already belongs to another title",
                id.provider(),
                id.key()
            )));
        }
        Some((_, was_primary)) => {
            if primary && !was_primary {
                return Err(AppError::Conflict(
                    "a title's provider is not changed by linking".into(),
                ));
            }
            sqlx::query(
                "UPDATE title_external SET gone_at = NULL WHERE provider = ? AND external_id = ?",
            )
            .bind(id.provider())
            .bind(id.key())
            .execute(&mut *conn)
            .await?;
        }
        None => {
            sqlx::query(
                "INSERT INTO title_external (title_id, provider, external_id, is_primary, added_at)
                 VALUES (?, ?, ?, ?, ?)",
            )
            .bind(title_id)
            .bind(id.provider())
            .bind(id.key())
            .bind(primary)
            .bind(Utc::now().stamp())
            .execute(&mut *conn)
            .await?;
        }
    }
    Ok(())
}

/// The provider no longer has this id. The title and its history stay.
pub async fn mark_gone(pool: &SqlitePool, id: &ExternalId) -> AppResult<()> {
    sqlx::query(
        "UPDATE title_external SET gone_at = COALESCE(gone_at, ?)
          WHERE provider = ? AND external_id = ?",
    )
    .bind(Utc::now().stamp())
    .bind(id.provider())
    .bind(id.key())
    .execute(pool)
    .await?;
    Ok(())
}

// --- titles ---------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct TitleRow {
    pub id: i64,
    pub kind: String,
    pub name: String,
    pub overview: Option<String>,
    pub poster_path: Option<String>,
    pub backdrop_path: Option<String>,
    pub logo_path: Option<String>,
    pub release_date: Option<String>,
    pub last_air_date: Option<String>,
    pub tmdb_status: Option<String>,
    pub runtime: Option<i64>,
    pub episode_count: Option<i64>,
    pub season_count: Option<i64>,
    pub genres_json: String,
    pub tmdb_vote: Option<f64>,
    pub collection_id: Option<i64>,
    pub accent_json: Option<String>,
    #[serde(skip)]
    pub refreshed_at: Option<String>,
    /// A book's length, from its English edition.
    pub pages: Option<i64>,
    /// A light novel: of kind `manga`, as AniList files it, and shown with
    /// books.
    pub light_novel: bool,
}

impl TitleRow {
    /// How many steps there are to it: episodes, chapters, issues, or for a
    /// book whose chapters nobody counted its pages (`READ_TOTAL`).
    pub fn read_total(&self) -> i64 {
        self.episode_count
            .filter(|n| *n > 0)
            .or(self.pages)
            .unwrap_or(0)
    }
}

/// The columns of `TitleRow`, for queries that read titles with `t` as the
/// title's alias.
pub const TITLE_COLUMNS: &str = "t.id, t.kind, t.name, t.overview, t.poster_path, t.backdrop_path,
        t.logo_path, t.release_date, t.last_air_date, t.tmdb_status, t.runtime, t.episode_count,
        t.season_count, t.genres_json, t.tmdb_vote, t.collection_id, t.accent_json,
        t.refreshed_at, t.pages, t.light_novel";

pub fn parse_accent(raw: Option<&str>) -> Palette {
    raw.and_then(|s| serde_json::from_str(s).ok())
        .unwrap_or_default()
}

pub fn parse_genres(raw: &str) -> Vec<String> {
    serde_json::from_str(raw).unwrap_or_default()
}

pub async fn get_title(pool: &SqlitePool, id: i64) -> AppResult<TitleRow> {
    sqlx::query_as::<_, TitleRow>(sqlx::AssertSqlSafe(format!(
        "SELECT {TITLE_COLUMNS} FROM title t WHERE t.id = ?"
    )))
    .bind(id)
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| AppError::NotFound("no such title".into()))
}

/// The title a provider id names, made from the provider's detail if the
/// catalog does not have it yet, and refreshed from it if it does. Gives
/// Frog's id and the detail, TMDB's or shaped like TMDB's, so callers can
/// draw cast, videos and providers from the same answer.
pub async fn ensure(state: &AppState, id: &ExternalId) -> AppResult<(i64, Value)> {
    match id {
        ExternalId::Tmdb { kind, id: tmdb_id } => ensure_tmdb(state, id, kind, *tmdb_id).await,
        ExternalId::AniList(media_id) => ensure_anilist(state, *media_id).await,
        ExternalId::OpenLibrary(work) => ensure_openlibrary(state, *work).await,
        ExternalId::Hardcover(book) => ensure_hardcover(state, *book).await,
        ExternalId::HardcoverSeries(_) | ExternalId::Metron(_) => ensure_comic(state, id).await,
        ExternalId::Imdb(_) | ExternalId::Isbn(_) => Err(AppError::BadRequest(format!(
            "{} reads titles from TMDB, AniList, Open Library, Hardcover or Metron.",
            crate::brand::NAME
        ))),
    }
}

/// A title by Frog's id, with its detail from its primary provider.
///
/// What it promises:
/// - **It fails only for a title Frog does not have** (`NotFound`), or for a
///   provider id that names another title, which is a fault. A provider that
///   is slow, down or no longer lists the title never stops it opening.
/// - **The row is this title's**, as stored, never another's.
/// - **It never waits for TMDB for a title already stored.** A TMDB detail
///   past its time is returned as it was and fetched again behind the call.
/// - **The detail is the provider's own answer, as fresh as Frog has it,
///   or, when no answer was ever kept, only the name and overview Frog
///   stored** (`only_kept` says which). That is enough to draw a page and
///   nothing to write from: anything that stores what the detail says
///   (credits, seasons, episodes) uses `load_answered` instead.
pub async fn load(state: &AppState, title_id: i64) -> AppResult<(TitleRow, Value)> {
    let row = get_title(&state.pool, title_id).await?;
    let Some(source) = primary(&state.pool, title_id).await? else {
        return Ok((row.clone(), kept_detail(&row)));
    };
    // Opening a page is a read. A title already stored opens from what was
    // last fetched; a detail past its time is fetched behind the page, which
    // never waits for TMDB or rewrites a title that has not changed.
    if let ExternalId::Tmdb { kind, id } = &source {
        let stored = row.refreshed_at.is_some();
        if let Some((detail, current)) = state.tmdb.kept(kind, *id).await.filter(|_| stored) {
            if !current {
                let (state, source) = (state.clone(), source.clone());
                tokio::spawn(async move {
                    if let Err(e) = ensure(&state, &source).await {
                        tracing::debug!(title_id, error = %e, "title not refreshed");
                    }
                });
            }
            return Ok((row, detail));
        }
    }
    let (id, detail) = match ensure(state, &source).await {
        Ok(found) => found,
        // The provider is slow or down, and Frog already holds this title: it
        // opens from what was kept, as old as that is, rather than failing.
        Err(e) => {
            tracing::warn!(title_id, error = %e, "title opened from what Frog kept");
            let kept = match &source {
                ExternalId::Tmdb { kind, id } => state.tmdb.kept(kind, *id).await.map(|k| k.0),
                _ => None,
            };
            let detail = kept.unwrap_or_else(|| kept_detail(&row));
            return Ok((row, detail));
        }
    };
    if id != title_id {
        // The provider id was linked to this title a moment ago; it cannot
        // name another one.
        return Err(AppError::Other(anyhow::anyhow!(
            "title {title_id}'s provider names title {id}"
        )));
    }
    Ok((get_title(&state.pool, title_id).await?, detail))
}

/// The detail of a title as Frog kept it, for when no provider answers.
fn kept_detail(row: &TitleRow) -> Value {
    json!({ "name": row.name, "overview": row.overview, KEPT_ONLY: true })
}

/// Marks a detail that is only what Frog stored, not a provider's answer.
const KEPT_ONLY: &str = "frog_kept_only";

/// Whether `load` could give only the name and overview Frog stored.
pub fn only_kept(detail: &Value) -> bool {
    detail[KEPT_ONLY].as_bool() == Some(true)
}

/// `load`, for anything that writes what the detail says: a title no
/// provider answered for is an error here, so a credits or seasons pass
/// during an outage stops rather than storing "nobody" and "no seasons".
pub async fn load_answered(state: &AppState, title_id: i64) -> AppResult<(TitleRow, Value)> {
    let (row, detail) = load(state, title_id).await?;
    if only_kept(&detail) {
        return Err(AppError::Other(anyhow::anyhow!(
            "no provider answered for title {title_id}"
        )));
    }
    Ok((row, detail))
}

async fn ensure_tmdb(
    state: &AppState,
    id: &ExternalId,
    kind: &str,
    tmdb_id: i64,
) -> AppResult<(i64, Value)> {
    let fetched = match kind {
        "movie" => state.tmdb.movie(tmdb_id).await,
        "tv" => state.tmdb.tv(tmdb_id).await,
        other => return Err(AppError::BadRequest(format!("unknown kind {other}"))),
    };
    let detail = match fetched {
        Ok(detail) => detail,
        Err(AppError::NotFound(m)) => {
            // Gone from TMDB: a title Frog has keeps opening with what it kept.
            let Some(title_id) = find_exact(&state.pool, id).await? else {
                return Err(AppError::NotFound(m));
            };
            mark_gone(&state.pool, id).await?;
            tracing::info!(title_id, tmdb = %id.key(), "TMDB no longer has this title");
            let row = get_title(&state.pool, title_id).await?;
            return Ok((title_id, kept_detail(&row)));
        }
        Err(e) => return Err(e),
    };
    let core = TitleCore::from_detail(kind, &detail)
        .ok_or_else(|| AppError::Tmdb("TMDB returned a title with no name".into()))?;
    let title_id = keep(state, id, &core, &detail).await?;
    crate::quality::record(
        &state.pool,
        title_id,
        &crate::quality::Facts::from_tmdb(kind, &detail),
    )
    .await?;
    Ok((title_id, detail))
}

/// A title TMDB does not have, from AniList, in TMDB's shape
/// (`anilist::media`): stored and returned like any other, episodes and all.
/// AniList out of reach, a title Frog has opens with what it kept.
async fn ensure_anilist(state: &AppState, media_id: i64) -> AppResult<(i64, Value)> {
    let pool = &state.pool;
    let id = ExternalId::AniList(media_id);
    let existing = find_exact(pool, &id).await?;
    let media = match crate::anilist::media::fetch(state, media_id).await {
        Ok(media) => media,
        Err(e) => {
            let Some(title_id) = existing else {
                return Err(e);
            };
            if matches!(e, AppError::NotFound(_)) {
                mark_gone(pool, &id).await?;
            }
            tracing::debug!(media_id, error = %e, "AniList detail unavailable; using what is kept");
            let row = get_title(pool, title_id).await?;
            return Ok((title_id, kept_detail(&row)));
        }
    };
    let kind = match existing {
        // A kept title keeps its kind.
        Some(title_id) => get_title(pool, title_id).await?.kind,
        None => crate::anilist::media::kind_of(&media).to_string(),
    };
    // A film, or a series' first season, that TMDB has too opens as TMDB's,
    // with this AniList id pointing at it, rather than as a second copy.
    if existing.is_none() && (kind == "movie" || kind == "tv") {
        if let Some(found) = tmdb_twin(state, &id, &media, &kind).await {
            return Ok(found);
        }
    }
    let detail = crate::anilist::media::as_tmdb(state, &kind, &media).await?;
    let core = TitleCore::from_detail(&kind, &detail)
        .ok_or_else(|| AppError::AniList("AniList returned a title with no name".into()))?;
    let title_id = keep(state, &id, &core, &detail).await?;
    set_light_novel(pool, title_id, crate::anilist::media::is_novel(&media)).await?;
    crate::quality::record(
        pool,
        title_id,
        &crate::quality::Facts::from_anilist(&kind, &media),
    )
    .await?;
    if kind == "tv" {
        upsert_episodes(pool, title_id, &crate::anilist::media::episodes(&media)).await?;
    }
    Ok((title_id, detail))
}

/// A book from Open Library: its work, as its English edition presents it,
/// in TMDB's shape (`openlibrary::detail`). A work with no English edition
/// is not one Frog keeps. Open Library out of reach, a book Frog has opens
/// with what it kept.
async fn ensure_openlibrary(state: &AppState, work: i64) -> AppResult<(i64, Value)> {
    let pool = &state.pool;
    let id = ExternalId::OpenLibrary(work);
    let existing = find_exact(pool, &id).await?;
    let detail = match crate::openlibrary::detail(state, work).await {
        Ok(detail) => detail,
        Err(e) => {
            let Some(title_id) = existing else {
                return Err(e);
            };
            if matches!(e, AppError::NotFound(_)) {
                mark_gone(pool, &id).await?;
            }
            tracing::debug!(work, error = %e, "Open Library detail unavailable; using what is kept");
            let row = get_title(pool, title_id).await?;
            return Ok((title_id, kept_detail(&row)));
        }
    };
    let core = TitleCore::from_detail("book", &detail)
        .ok_or_else(|| AppError::Other(anyhow::anyhow!("Open Library gave a book no name")))?;
    let title_id = keep(state, &id, &core, &detail).await?;
    crate::quality::record(
        pool,
        title_id,
        &crate::quality::Facts::from_book(crate::tmdb::models::Source::OpenLibrary, &detail),
    )
    .await?;
    let mut conn = pool.acquire().await?;
    for isbn in crate::openlibrary::isbns(&detail) {
        // Open Library has given two works one ISBN; the first keeps it.
        if let Err(e) = link(&mut conn, title_id, &ExternalId::Isbn(isbn.clone()), false).await {
            tracing::debug!(title_id, isbn, error = %e, "ISBN not linked");
        }
    }
    Ok((title_id, detail))
}

/// A book from Hardcover, in TMDB's shape (`hardcover::detail`). A book
/// Frog already keeps under one of its ISBNs (from Open Library, before
/// Hardcover was asked) is that title: Hardcover's id is linked to it and
/// it stays Open Library's. Hardcover out of reach, a book Frog has opens
/// with what it kept.
async fn ensure_hardcover(state: &AppState, book: i64) -> AppResult<(i64, Value)> {
    let pool = &state.pool;
    let asked = ExternalId::Hardcover(book);
    let existing = find_exact(pool, &asked).await?;
    let detail = match crate::hardcover::detail(state, book).await {
        Ok(detail) => detail,
        Err(e) => {
            let Some(title_id) = existing else {
                return Err(e);
            };
            if matches!(e, AppError::NotFound(_)) {
                mark_gone(pool, &asked).await?;
            }
            tracing::debug!(book, error = %e, "Hardcover detail unavailable; using what is kept");
            let row = get_title(pool, title_id).await?;
            return Ok((title_id, kept_detail(&row)));
        }
    };
    // A Hardcover id linked to a book Open Library describes only finds it:
    // Hardcover's answer does not rewrite that title.
    if let Some(title_id) = existing {
        if !matches!(
            primary(pool, title_id).await?,
            Some(ExternalId::Hardcover(_))
        ) {
            return Ok((title_id, detail));
        }
    }
    // A manga's volume is its manga: opened, added or imported, it is read
    // there, volume by volume (`volumes::tick`).
    if existing.is_none() {
        let drawn = detail["comic"].as_bool() == Some(true);
        let name = detail["name"].as_str().unwrap_or("");
        if let Some(manga) = crate::volumes::manga_of_book(pool, name, drawn).await? {
            let row = get_title(pool, manga).await?;
            return Ok((manga, kept_detail(&row)));
        }
        // A manga or a light novel AniList has is AniList's, whichever
        // address it was opened by. Only what may be one is asked about.
        let authors: Vec<String> = detail["authors"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|a| a.as_str().map(str::to_lowercase))
            .collect();
        if drawn
            || detail["manga"].as_bool() == Some(true)
            || !manga_makers_among(pool, &authors).await?.is_empty()
        {
            if let Some(theirs) = crate::volumes::anilists(state, &detail, true).await {
                return ensure_anilist(state, theirs.id).await;
            }
        }
    }
    // A book Hardcover merged into another is that other one.
    let id = match detail["id"].as_i64() {
        Some(other) if other != book => ExternalId::Hardcover(other),
        _ => asked.clone(),
    };
    let isbns = crate::openlibrary::isbns(&detail);
    let mut conn = pool.acquire().await?;
    if existing.is_none() && find_exact(pool, &id).await?.is_none() {
        for isbn in &isbns {
            let Some(title_id) = find(pool, &ExternalId::Isbn(isbn.clone())).await? else {
                continue;
            };
            for alias in [&id, &asked] {
                if let Err(e) = link(&mut conn, title_id, alias, false).await {
                    tracing::debug!(title_id, error = %e, "Hardcover id not linked");
                }
            }
            return Ok((title_id, detail));
        }
    }
    // A graphic novel is a comic, unless Frog has kept it as a book already.
    let kind = match find_exact(pool, &id).await? {
        Some(kept) => get_title(pool, kept).await?.kind,
        None if detail["comic"].as_bool() == Some(true) => "comic".to_string(),
        None => "book".to_string(),
    };
    let core = TitleCore::from_detail(&kind, &detail)
        .ok_or_else(|| AppError::Other(anyhow::anyhow!("Hardcover gave a book no name")))?;
    let title_id = keep(state, &id, &core, &detail).await?;
    if id != asked {
        if let Err(e) = link(&mut conn, title_id, &asked, false).await {
            tracing::debug!(title_id, error = %e, "merged Hardcover id not linked");
        }
    }
    crate::quality::record(
        pool,
        title_id,
        &crate::quality::Facts::from_book(crate::tmdb::models::Source::Hardcover, &detail),
    )
    .await?;
    for isbn in &isbns {
        if let Err(e) = link(&mut conn, title_id, &ExternalId::Isbn(isbn.clone()), false).await {
            tracing::debug!(title_id, isbn, error = %e, "ISBN not linked");
        }
    }
    drop(conn);
    open_library_twin(state, title_id, isbns);
    Ok((title_id, detail))
}

/// A comic series, Metron's or one Hardcover holds whole, in TMDB's shape
/// (`metron::detail`, `hardcover::comic_detail`): its issues or volumes are
/// its chapters. Its source out of reach, a comic Frog has opens with what
/// it kept.
async fn ensure_comic(state: &AppState, asked: &ExternalId) -> AppResult<(i64, Value)> {
    let pool = &state.pool;
    // A series that carries an older one on is that comic (`metron::index`).
    let run = match asked {
        ExternalId::Metron(id) => crate::metron::index::run(pool, *id).await?,
        _ => Vec::new(),
    };
    let first = run.first().map(|id| ExternalId::Metron(*id));
    let asked = first.as_ref().unwrap_or(asked);
    let existing = find_exact(pool, asked).await?;
    let asking = match asked {
        ExternalId::HardcoverSeries(id) => crate::hardcover::comic_detail(state, *id).await,
        ExternalId::Metron(id) => crate::metron::detail(state, *id).await,
        _ => Err(AppError::BadRequest("not a comic's id".into())),
    };
    let detail = match asking {
        Ok(detail) => detail,
        Err(e) => {
            let Some(title_id) = existing else {
                return Err(e);
            };
            if matches!(e, AppError::NotFound(_)) {
                mark_gone(pool, asked).await?;
            }
            tracing::debug!(id = asked.key(), error = %e, "comic unavailable; using what is kept");
            let row = get_title(pool, title_id).await?;
            return Ok((title_id, kept_detail(&row)));
        }
    };
    // A manga is AniList's, whoever printed it as a comic. Metron's are
    // asked about only under a manga's name.
    if existing.is_none() {
        let name = detail["name"].as_str().unwrap_or("").to_lowercase();
        let hardcovers = matches!(asked, ExternalId::HardcoverSeries(_));
        if hardcovers || !manga_names_among(pool, &[name]).await?.is_empty() {
            let mut drawn = detail.clone();
            drawn["comic"] = serde_json::json!(true);
            if let Some(theirs) = crate::volumes::anilists(state, &drawn, true).await {
                return ensure_anilist(state, theirs.id).await;
            }
        }
    }
    let core = TitleCore::from_detail("comic", &detail)
        .ok_or_else(|| AppError::Other(anyhow::anyhow!("a comic came with no name")))?;
    let title_id = keep(state, asked, &core, &detail).await?;
    let mut conn = pool.acquire().await?;
    for part in run.iter().skip(1) {
        if let Err(e) = link(&mut conn, title_id, &ExternalId::Metron(*part), false).await {
            tracing::debug!(title_id, part, error = %e, "a comic's later series not linked");
        }
    }
    Ok((title_id, detail))
}

/// Which of `names`, in lower case, are a manga's: one Frog keeps, or a
/// well known one (`spelling`).
pub async fn manga_names_among(
    pool: &SqlitePool,
    names: &[String],
) -> AppResult<std::collections::HashSet<String>> {
    let rows: Vec<(String,)> = sqlx::query_as(
        "SELECT DISTINCT lower(name) FROM title
          WHERE kind = 'manga' AND merged_into IS NULL
            AND lower(name) IN (SELECT value FROM json_each(?))",
    )
    .bind(serde_json::json!(names).to_string())
    .fetch_all(pool)
    .await?;
    let mut found = crate::spelling::manga_among(pool, names).await?;
    found.extend(rows.into_iter().map(|(n,)| n));
    Ok(found)
}

/// Which of `people`, in lower case, made a manga Frog keeps. A book of
/// theirs may be that manga's novel, whatever its readers file it as:
/// *Another MONSTER* says nothing but who wrote it.
pub async fn manga_makers_among(
    pool: &SqlitePool,
    people: &[String],
) -> AppResult<std::collections::HashSet<String>> {
    let rows: Vec<(String,)> = sqlx::query_as(
        "SELECT DISTINCT lower(p.name) FROM title t
           JOIN title_person p ON p.title_id = t.id AND p.role = 'creator'
          WHERE t.kind = 'manga' AND t.merged_into IS NULL
            AND lower(p.name) IN (SELECT value FROM json_each(?))",
    )
    .bind(serde_json::json!(people).to_string())
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(|(n,)| n).collect())
}

/// Link a Hardcover book to its Open Library work, found by ISBN, behind
/// the call: the films made from a book are found through Open Library's
/// ids (`adaptations`). A book with no such work simply has no film link.
fn open_library_twin(state: &AppState, title_id: i64, isbns: Vec<String>) {
    let state = state.clone();
    tokio::spawn(async move {
        let has_one: Option<(i64,)> = sqlx::query_as(
            "SELECT 1 FROM title_external WHERE title_id = ? AND provider = 'openlibrary'",
        )
        .bind(title_id)
        .fetch_optional(&state.pool)
        .await
        .ok()
        .flatten();
        if has_one.is_some() {
            return;
        }
        for isbn in isbns.iter().take(3) {
            let Ok(Some(work)) = crate::openlibrary::work_of_isbn(&state, isbn).await else {
                continue;
            };
            let Ok(mut conn) = state.pool.acquire().await else {
                return;
            };
            if let Err(e) = link(&mut conn, title_id, &ExternalId::OpenLibrary(work), false).await {
                tracing::debug!(title_id, work, error = %e, "Open Library work not linked");
            }
            return;
        }
    });
}

/// The most chapters a book's count may say, and the most pages.
pub const MAX_CHAPTERS: i64 = 2_000;
pub const MAX_PAGES: i64 = 20_000;

/// Pages a chapter counts as where one of the two is not known.
pub const PAGES_A_CHAPTER: i64 = 12;

/// Whether a title `t` is a book read by the page: nobody has counted its
/// chapters. SQL, for the queries that read progress.
pub const BY_PAGE: &str = "(t.kind = 'book' AND COALESCE(t.episode_count, 0) = 0)";

/// How far a title `t` that is read goes: its chapters or issues, else its
/// pages.
pub const READ_TOTAL: &str = "COALESCE(NULLIF(t.episode_count, 0), NULLIF(t.pages, 0))";

/// How many pages one step in a title `t` is, so books read by the chapter
/// and by the page add up in Stats. 1 for anything but a book by chapters.
pub const PAGES_EACH: &str =
    "(CASE WHEN t.kind <> 'book' OR COALESCE(t.episode_count, 0) = 0 THEN 1.0
         WHEN t.pages > 0 THEN 1.0 * t.pages / t.episode_count ELSE 12.0 END)";

/// How many chapters a book has, as a reader counted them. No source
/// knows, so whoever reads it first says, and anyone may correct it;
/// `None` forgets the count. Only for books.
///
/// A book with its chapters counted is read by the chapter, any other by
/// the page, so the first count and the last taken away turn everyone's
/// place in it from one into the other.
pub async fn set_chapters(
    pool: &SqlitePool,
    title_id: i64,
    chapters: Option<i64>,
) -> AppResult<()> {
    let chapters = chapters.filter(|n| *n > 0);
    if chapters.is_some_and(|n| n > MAX_CHAPTERS) {
        return Err(AppError::BadRequest(format!(
            "A book has at most {MAX_CHAPTERS} chapters here."
        )));
    }
    let mut tx = pool.begin().await?;
    let book: Option<(Option<i64>, Option<i64>)> =
        sqlx::query_as("SELECT episode_count, pages FROM title WHERE id = ? AND kind = 'book'")
            .bind(title_id)
            .fetch_optional(&mut *tx)
            .await?;
    let Some((before, pages)) = book else {
        return Err(AppError::BadRequest(
            "Only a book's chapters are counted by hand.".into(),
        ));
    };
    sqlx::query("UPDATE title SET episode_count = ? WHERE id = ?")
        .bind(chapters)
        .bind(title_id)
        .execute(&mut *tx)
        .await?;
    if let Some(by) = step_change(
        before.filter(|n| *n > 0),
        chapters,
        pages.filter(|n| *n > 0),
    ) {
        rescale(&mut tx, title_id, by).await?;
    }
    tx.commit().await?;
    Ok(())
}

/// Turn everyone's place in a book into the same place where one step is
/// `by` of what it was: from chapters to pages, or to an edition of another
/// length.
async fn rescale(conn: &mut SqliteConnection, title_id: i64, by: f64) -> AppResult<()> {
    sqlx::query(
        "UPDATE library_entry SET progress = CAST(ROUND(progress * ?1) AS INTEGER)
          WHERE title_id = ?2 AND progress > 0",
    )
    .bind(by)
    .bind(title_id)
    .execute(&mut *conn)
    .await?;
    sqlx::query(
        "UPDATE chapter_read
            SET chapter = MAX(1, CAST(ROUND(chapter * ?1) AS INTEGER)),
                span = MAX(1, CAST(ROUND(chapter * ?1) AS INTEGER)
                              - CAST(ROUND((chapter - span) * ?1) AS INTEGER))
          WHERE title_id = ?2",
    )
    .bind(by)
    .bind(title_id)
    .execute(&mut *conn)
    .await?;
    Ok(())
}

/// Whether anyone but `user_id` has a place in this book. A count changed
/// under them moves that place, so the route asks before a member changes it.
pub async fn read_by_others(pool: &SqlitePool, title_id: i64, user_id: i64) -> AppResult<bool> {
    let (found,): (bool,) = sqlx::query_as(
        "SELECT EXISTS (SELECT 1 FROM library_entry
                         WHERE title_id = ? AND user_id != ? AND progress > 0)",
    )
    .bind(title_id)
    .bind(user_id)
    .fetch_one(pool)
    .await?;
    Ok(found)
}

/// Books Open Library still describes that were not looked up at Hardcover
/// lately, as (id, name).
pub async fn open_library_books(pool: &SqlitePool, most: i64) -> AppResult<Vec<(i64, String)>> {
    Ok(sqlx::query_as(
        "SELECT t.id, t.name FROM title t
           JOIN title_external x ON x.title_id = t.id AND x.is_primary = 1
          WHERE t.kind = 'book' AND t.merged_into IS NULL AND x.provider = 'openlibrary'
            AND NOT EXISTS (SELECT 1 FROM tmdb_cache c
                             WHERE c.cache_key = ? || t.id AND c.expires_at > ?)
          ORDER BY t.id LIMIT ?",
    )
    .bind(crate::hardcover::LOOKED_UP)
    .bind(Utc::now().stamp())
    .bind(most)
    .fetch_all(pool)
    .await?)
}

/// Let Hardcover describe a book Open Library did. The title stays the same
/// one and keeps Open Library's id beside it. A book read by the page keeps
/// its readers at the same place in Hardcover's edition. `false` when that
/// Hardcover book is already another title here, which nothing joins unasked.
pub async fn move_to_hardcover(
    state: &AppState,
    title_id: i64,
    book: &ExternalId,
) -> AppResult<bool> {
    let ExternalId::Hardcover(asked) = book else {
        return Ok(false);
    };
    let detail = crate::hardcover::detail(state, *asked).await?;
    // A book Hardcover merged into another is that other one.
    let id = ExternalId::Hardcover(detail["id"].as_i64().unwrap_or(*asked));
    if find(&state.pool, &id)
        .await?
        .is_some_and(|other| other != title_id)
    {
        return Ok(false);
    }
    let pages = TitleCore::from_detail("book", &detail)
        .and_then(|core| core.pages)
        .filter(|n| *n > 0);
    let mut tx = state.pool.begin().await?;
    let (chapters, before): (Option<i64>, Option<i64>) =
        sqlx::query_as("SELECT episode_count, pages FROM title WHERE id = ? AND kind = 'book'")
            .bind(title_id)
            .fetch_one(&mut *tx)
            .await?;
    let by_page = chapters.unwrap_or(0) == 0;
    if let (true, Some(before), Some(after)) = (by_page, before.filter(|n| *n > 0), pages) {
        if before != after {
            rescale(&mut tx, title_id, after as f64 / before as f64).await?;
        }
    }
    sqlx::query("UPDATE title SET pages = COALESCE(?, pages) WHERE id = ?")
        .bind(pages)
        .bind(title_id)
        .execute(&mut *tx)
        .await?;
    sqlx::query("UPDATE title_external SET is_primary = 0 WHERE title_id = ?")
        .bind(title_id)
        .execute(&mut *tx)
        .await?;
    link(&mut tx, title_id, &id, false).await?;
    sqlx::query(
        "UPDATE title_external SET is_primary = 1
          WHERE title_id = ? AND provider = ? AND external_id = ?",
    )
    .bind(title_id)
    .bind(id.provider())
    .bind(id.key())
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    ensure(state, &id).await?;
    Ok(true)
}

/// What a place in a book is multiplied by when its chapters are counted
/// for the first time (pages to chapters) or no longer (back to pages);
/// `None` when it goes on in the same steps. Pure.
fn step_change(before: Option<i64>, after: Option<i64>, pages: Option<i64>) -> Option<f64> {
    let each = |chapters: i64| pages.map_or(PAGES_A_CHAPTER as f64, |p| p as f64 / chapters as f64);
    match (before, after) {
        (None, Some(n)) => Some(1.0 / each(n)),
        (Some(n), None) => Some(each(n)),
        _ => None,
    }
}

/// How many pages a book has, for one that came without a length. The
/// count is the same for everyone reading it; a source that knows better
/// writes over it.
pub async fn set_pages(pool: &SqlitePool, title_id: i64, pages: i64) -> AppResult<()> {
    if !(1..=MAX_PAGES).contains(&pages) {
        return Err(AppError::BadRequest(format!(
            "A book has 1 to {MAX_PAGES} pages here."
        )));
    }
    let done = sqlx::query("UPDATE title SET pages = ? WHERE id = ? AND kind = 'book'")
        .bind(pages)
        .bind(title_id)
        .execute(pool)
        .await?
        .rows_affected();
    if done == 0 {
        return Err(AppError::BadRequest(
            "Only a book's pages are counted by hand.".into(),
        ));
    }
    Ok(())
}

/// The TMDB id an AniList film, or series' first season, already is.
async fn on_tmdb(state: &AppState, media: &Value, kind: &str) -> AppResult<Option<i64>> {
    match kind {
        "movie" => crate::anilist::film_on_tmdb(state, media).await,
        "tv" => crate::anilist::series_on_tmdb(state, media).await,
        _ => Ok(None),
    }
}

/// The TMDB title an AniList film or first season already is, linked to its
/// AniList id. A failed lookup is no answer: it opens from AniList, as before.
async fn tmdb_twin(
    state: &AppState,
    id: &ExternalId,
    media: &Value,
    kind: &str,
) -> Option<(i64, Value)> {
    let tmdb_id = match on_tmdb(state, media, kind).await {
        Ok(found) => found?,
        Err(e) => {
            tracing::debug!(anilist = %id.key(), error = %e, "no TMDB lookup for an AniList title");
            return None;
        }
    };
    let tmdb = ExternalId::tmdb(kind, tmdb_id);
    let (title_id, detail) = ensure_tmdb(state, &tmdb, kind, tmdb_id).await.ok()?;
    let mut conn = state.pool.acquire().await.ok()?;
    if let Err(e) = link(&mut conn, title_id, id, false).await {
        tracing::debug!(anilist = %id.key(), title_id, error = %e, "AniList title not linked");
    }
    Some((title_id, detail))
}

/// The TMDB title an AniList-only film or first season is, for merging the
/// two. `None` when it is not certain, or the title is not AniList-only.
pub async fn twin_of(state: &AppState, title_id: i64) -> AppResult<Option<i64>> {
    let Some(ExternalId::AniList(media_id)) = primary(&state.pool, title_id).await? else {
        return Ok(None);
    };
    let kind = get_title(&state.pool, title_id).await?.kind;
    let media = crate::anilist::media::fetch(state, media_id).await?;
    if crate::anilist::media::kind_of(&media) != kind {
        return Ok(None);
    }
    let Some(tmdb_id) = on_tmdb(state, &media, &kind).await? else {
        return Ok(None);
    };
    let (twin, detail) =
        ensure_tmdb(state, &ExternalId::tmdb(&kind, tmdb_id), &kind, tmdb_id).await?;
    if kind == "tv" && twin != title_id {
        // Its first season's episodes, so watches can move onto them.
        ensure_episodes(state, twin, Some(&detail)).await?;
    }
    Ok((twin != title_id).then_some(twin))
}

/// Store a title's detail under the provider id it came from: a new title
/// with that provider as primary, or the title already linked to it brought
/// up to date. Then what comes next, the page tint and the credits Stats
/// ranks.
async fn keep(
    state: &AppState,
    id: &ExternalId,
    core: &TitleCore,
    detail: &Value,
) -> AppResult<i64> {
    let pool = &state.pool;
    let title_id = match find_exact(pool, id).await? {
        Some(title_id) => {
            update_title(pool, title_id, core).await?;
            let mut conn = pool.acquire().await?;
            link(&mut conn, title_id, id, false).await?;
            title_id
        }
        None => insert_title(pool, id, core).await?,
    };
    if let Some(imdb) = core.imdb_id.as_deref().filter(|s| s.starts_with("tt")) {
        let mut conn = pool.acquire().await?;
        if let Err(e) = link(&mut conn, title_id, &ExternalId::Imdb(imdb.into()), false).await {
            // TMDB has given one IMDb id to two entries before; the first keeps it.
            tracing::debug!(title_id, imdb, error = %e, "IMDb id not linked");
        }
    }

    // What the provider says comes next: a show between two episodes of one
    // season is airing, one waiting for an episode 1 is between seasons.
    let next = &detail["next_episode_to_air"];
    sqlx::query(
        "UPDATE title SET next_air_date = ?, next_air_season = ?, next_air_episode = ? WHERE id = ?",
    )
    .bind(next["air_date"].as_str().filter(|d| !d.is_empty()))
    .bind(next["season_number"].as_i64())
    .bind(next["episode_number"].as_i64())
    .bind(title_id)
    .execute(pool)
    .await?;

    store_origin(pool, title_id, detail).await?;
    ensure_palette(state, title_id, core.poster_path.as_deref()).await;
    // Stats are a nice-to-have on top of the title; never fail the page for them.
    if let Err(e) = store_credits(pool, title_id, detail).await {
        tracing::warn!(title_id, error = %e, "could not store credits");
    }
    Ok(title_id)
}

/// A new title with `id` as its primary provider. Two requests making the
/// same title at once both insert; the one whose link lands keeps its row
/// and the other takes it back, so the catalog never holds two.
async fn insert_title(pool: &SqlitePool, id: &ExternalId, core: &TitleCore) -> AppResult<i64> {
    let mut tx = pool.begin().await?;
    let title_id = sqlx::query(
        "INSERT INTO title (kind, name, original_name, overview, poster_path, backdrop_path,
                            logo_path, release_date, last_air_date, tmdb_status, runtime,
                            episode_count, season_count, genres_json, tmdb_vote, collection_id,
                            refreshed_at, search_name, pages, page_changed_at)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(&core.kind)
    .bind(&core.name)
    .bind(&core.original_name)
    .bind(&core.overview)
    .bind(&core.poster_path)
    .bind(&core.backdrop_path)
    .bind(&core.logo_path)
    .bind(&core.release_date)
    .bind(&core.last_air_date)
    .bind(&core.tmdb_status)
    .bind(core.runtime)
    .bind(core.episode_count)
    .bind(core.season_count)
    .bind(&core.genres_json)
    .bind(core.tmdb_vote)
    .bind(core.collection_id)
    .bind(Utc::now().stamp())
    .bind(text::search_name(&core.name, core.original_name.as_deref()))
    .bind(core.pages)
    .bind(Utc::now().stamp())
    .execute(&mut *tx)
    .await?
    .last_insert_rowid();
    let linked = sqlx::query(
        "INSERT INTO title_external (title_id, provider, external_id, is_primary, added_at)
         VALUES (?, ?, ?, 1, ?)
         ON CONFLICT (provider, external_id) DO NOTHING",
    )
    .bind(title_id)
    .bind(id.provider())
    .bind(id.key())
    .bind(Utc::now().stamp())
    .execute(&mut *tx)
    .await?
    .rows_affected();
    if linked == 0 {
        drop(tx);
        return find_exact(pool, id)
            .await?
            .ok_or_else(|| AppError::Other(anyhow::anyhow!("title vanished while being made")));
    }
    tx.commit().await?;
    crate::indexnow::title_changed(title_id);
    Ok(title_id)
}

/// What a title's page shows a search engine: its head and first screen.
type HeadFacts = (
    String,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
);

async fn update_title(pool: &SqlitePool, title_id: i64, core: &TitleCore) -> AppResult<()> {
    // name, overview, release_date, poster_path, backdrop_path: a change
    // in any of them is a changed page for IndexNow and the sitemap. Most
    // refreshes change nothing, and those are not announced.
    let before: Option<HeadFacts> = sqlx::query_as(
        "SELECT name, overview, release_date, poster_path, backdrop_path FROM title WHERE id = ?",
    )
    .bind(title_id)
    .fetch_optional(pool)
    .await?;
    let after: HeadFacts = (
        core.name.clone(),
        core.overview.clone(),
        core.release_date.clone(),
        core.poster_path.clone(),
        core.backdrop_path.clone(),
    );
    let changed = before.as_ref() != Some(&after);
    if changed {
        crate::indexnow::title_changed(title_id);
    }
    // A book's chapters are its readers' to say (`set_chapters`): Open
    // Library never knows them, so its answer leaves them as they are.
    sqlx::query(
        "UPDATE title SET
            name = ?, original_name = ?, search_name = ?, overview = ?, poster_path = ?,
            backdrop_path = ?, logo_path = COALESCE(?, logo_path), release_date = ?,
            last_air_date = ?, tmdb_status = ?, runtime = ?,
            episode_count = CASE WHEN kind = 'book' THEN episode_count ELSE ? END,
            season_count = ?, genres_json = ?, tmdb_vote = ?, collection_id = ?,
            refreshed_at = ?, pages = COALESCE(?, pages),
            page_changed_at = COALESCE(?, page_changed_at)
          WHERE id = ?",
    )
    .bind(&core.name)
    .bind(&core.original_name)
    .bind(text::search_name(&core.name, core.original_name.as_deref()))
    .bind(&core.overview)
    .bind(&core.poster_path)
    .bind(&core.backdrop_path)
    .bind(&core.logo_path)
    .bind(&core.release_date)
    .bind(&core.last_air_date)
    .bind(&core.tmdb_status)
    .bind(core.runtime)
    .bind(core.episode_count)
    .bind(core.season_count)
    .bind(&core.genres_json)
    .bind(core.tmdb_vote)
    .bind(core.collection_id)
    .bind(Utc::now().stamp())
    .bind(core.pages)
    .bind(changed.then(|| Utc::now().stamp()))
    .bind(title_id)
    .execute(pool)
    .await?;
    Ok(())
}

/// What AniList says about an entry TMDB does not have.
pub struct LocalTitle<'a> {
    pub anilist_id: i64,
    pub kind: &'a str,
    pub name: &'a str,
    pub original_name: Option<&'a str>,
    pub release_date: Option<&'a str>,
    pub episodes: Option<i64>,
    /// AniList's release state, in the words TMDB uses for its own.
    pub status: Option<&'a str>,
    /// A light novel, which AniList files as a manga.
    pub light_novel: bool,
}

/// Say whether a title is a light novel.
async fn set_light_novel(pool: &SqlitePool, title_id: i64, is: bool) -> AppResult<()> {
    sqlx::query("UPDATE title SET light_novel = ?1 WHERE id = ?2 AND light_novel <> ?1")
        .bind(is)
        .bind(title_id)
        .execute(pool)
        .await?;
    Ok(())
}

/// The title an AniList entry is kept as while TMDB has nothing for it: one
/// per AniList id, shared like any title, with AniList as its provider.
/// Refreshed from the sync's own answer each time (no detail is read), and
/// brought back if it had been folded into a TMDB title before.
pub async fn ensure_local_title(pool: &SqlitePool, t: &LocalTitle<'_>) -> AppResult<i64> {
    let id = ExternalId::AniList(t.anilist_id);
    if let Some(title_id) = find_exact(pool, &id).await? {
        let (original,): (Option<String>,) =
            sqlx::query_as("SELECT original_name FROM title WHERE id = ?")
                .bind(title_id)
                .fetch_one(pool)
                .await?;
        sqlx::query(
            "UPDATE title SET name = ?, search_name = ?, release_date = COALESCE(?, release_date),
                    episode_count = ?, tmdb_status = ?, merged_into = NULL
              WHERE id = ?",
        )
        .bind(t.name)
        .bind(text::search_name(
            t.name,
            original.as_deref().or(t.original_name),
        ))
        .bind(t.release_date)
        .bind(t.episodes)
        .bind(t.status)
        .bind(title_id)
        .execute(pool)
        .await?;
        set_light_novel(pool, title_id, t.light_novel).await?;
        return Ok(title_id);
    }
    let core = TitleCore {
        kind: t.kind.to_string(),
        name: t.name.to_string(),
        original_name: t.original_name.map(str::to_string),
        release_date: t.release_date.map(str::to_string),
        episode_count: t.episodes,
        season_count: (t.kind == "tv").then_some(1),
        tmdb_status: t.status.map(str::to_string),
        ..TitleCore::default()
    };
    let title_id = insert_title(pool, &id, &core).await?;
    set_light_novel(pool, title_id, t.light_novel).await?;
    // Not read from AniList yet (`ensure` does that when it is opened), and
    // its credits come with that detail rather than the TMDB backfill.
    sqlx::query("UPDATE title SET refreshed_at = NULL, people_synced_at = ? WHERE id = ?")
        .bind(Utc::now().stamp())
        .bind(title_id)
        .execute(pool)
        .await?;
    Ok(title_id)
}

/// The origin countries kept on a title, empty when it was never asked.
pub async fn countries(pool: &SqlitePool, title_id: i64) -> AppResult<Vec<String>> {
    let kept: Option<(Option<String>,)> =
        sqlx::query_as("SELECT countries_json FROM title WHERE id = ?")
            .bind(title_id)
            .fetch_optional(pool)
            .await?;
    Ok(kept
        .and_then(|(json,)| json)
        .and_then(|json| serde_json::from_str(&json).ok())
        .unwrap_or_default())
}

/// A title's origin countries and original language from a TMDB detail:
/// `origin_country`, else the production countries, for both kinds.
pub fn origin(detail: &Value) -> (Vec<String>, String) {
    let codes = |list: &Value, key: Option<&str>| -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for c in list.as_array().into_iter().flatten() {
            let code = match key {
                Some(k) => c[k].as_str(),
                None => c.as_str(),
            };
            if let Some(code) = code.filter(|c| c.len() == 2) {
                let code = code.to_ascii_uppercase();
                if !out.contains(&code) {
                    out.push(code);
                }
            }
        }
        out
    };
    let mut countries = codes(&detail["origin_country"], None);
    if countries.is_empty() {
        countries = codes(&detail["production_countries"], Some("iso_3166_1"));
    }
    let language = detail["original_language"]
        .as_str()
        .filter(|l| l.len() == 2)
        .unwrap_or("")
        .to_ascii_lowercase();
    (countries, language)
}

/// Write `origin` onto the title. Empty values mark it as asked.
pub async fn store_origin(pool: &SqlitePool, title_id: i64, detail: &Value) -> AppResult<()> {
    let (countries, language) = origin(detail);
    sqlx::query("UPDATE title SET countries_json = ?, original_language = ? WHERE id = ?")
        .bind(serde_json::to_string(&countries).unwrap_or_else(|_| "[]".into()))
        .bind(language)
        .bind(title_id)
        .execute(pool)
        .await?;
    Ok(())
}

/// Replace the credits stats rank by. Marks the title as synced even when the
/// provider lists nobody, so the worker does not keep asking.
pub async fn store_credits(pool: &SqlitePool, title_id: i64, detail: &Value) -> AppResult<()> {
    let credits = models::stat_credits(detail);
    let mut tx = pool.begin().await?;
    sqlx::query("DELETE FROM title_person WHERE title_id = ?")
        .bind(title_id)
        .execute(&mut *tx)
        .await?;
    for c in &credits {
        sqlx::query(
            "INSERT INTO title_person (title_id, role, tmdb_id, name, profile_path, ord)
             VALUES (?, ?, ?, ?, ?, ?)",
        )
        .bind(title_id)
        .bind(c.role)
        .bind(c.tmdb_id)
        .bind(&c.name)
        .bind(&c.profile_path)
        .bind(c.ord)
        .execute(&mut *tx)
        .await?;
    }
    sqlx::query("DELETE FROM title_character WHERE title_id = ?")
        .bind(title_id)
        .execute(&mut *tx)
        .await?;
    for c in models::characters(detail) {
        sqlx::query(
            "INSERT INTO title_character (title_id, ord, name, search_name, actor, actor_id)
             VALUES (?, ?, ?, ?, ?, ?)",
        )
        .bind(title_id)
        .bind(c.ord)
        .bind(&c.name)
        .bind(text::words(&c.name).join(" "))
        .bind(&c.actor)
        .bind(c.actor_id)
        .execute(&mut *tx)
        .await?;
    }
    sqlx::query("UPDATE title SET people_synced_at = ? WHERE id = ?")
        .bind(Utc::now().stamp())
        .bind(title_id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(())
}

/// Derive the page tint from the poster once, then keep it. A tiny w92 thumb is
/// enough and costs about 5 KB.
async fn ensure_palette(state: &AppState, title_id: i64, poster_path: Option<&str>) {
    let Some(poster) = poster_path else { return };

    let existing: Option<(Option<String>,)> =
        sqlx::query_as("SELECT accent_json FROM title WHERE id = ?")
            .bind(title_id)
            .fetch_optional(&state.pool)
            .await
            .ok()
            .flatten();
    if matches!(existing, Some((Some(_),))) {
        return;
    }

    let bytes = match crate::images::cached_image(state, "w92", poster).await {
        Ok((_, b)) => b,
        Err(e) => {
            tracing::debug!(error = %e, "palette: could not load poster");
            return;
        }
    };

    if let Some(p) = palette::extract(&bytes) {
        let json = serde_json::to_string(&p).unwrap_or_default();
        if let Err(e) = sqlx::query("UPDATE title SET accent_json = ? WHERE id = ?")
            .bind(json)
            .bind(title_id)
            .execute(&state.pool)
            .await
        {
            tracing::debug!(title_id, error = %e, "palette not stored");
        }
    }
}

pub async fn upsert_episodes(
    pool: &SqlitePool,
    title_id: i64,
    episodes: &[EpisodeInfo],
) -> AppResult<()> {
    let episodes = changed_episodes(pool, title_id, episodes).await?;
    if episodes.is_empty() {
        return Ok(());
    }
    // When this listing learned each day (`dated_at`): an episode listed or
    // dated after it aired is still announced (`crate::announce`).
    let now = Utc::now().stamp();
    let mut tx = pool.begin().await?;
    for e in episodes {
        sqlx::query(
            "INSERT INTO episode (title_id, season_number, episode_number, tmdb_episode_id,
                                  name, overview, still_path, air_date, runtime, tmdb_vote,
                                  episode_type, dated_at)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
             ON CONFLICT (title_id, season_number, episode_number) DO UPDATE SET
                dated_at = CASE WHEN episode.air_source IN ('tvmaze', 'anilist')
                                     OR episode.air_date IS excluded.air_date
                                THEN episode.dated_at ELSE excluded.dated_at END,
                tmdb_episode_id = excluded.tmdb_episode_id,
                name = excluded.name,
                overview = excluded.overview,
                still_path = excluded.still_path,
                                -- While TVmaze or AniList dates an episode, its day and moment
                -- are theirs (crate::airtime). Otherwise TMDB's day, and a
                -- moment worked out for another day no longer holds.
                air_at = CASE WHEN episode.air_source IN ('tvmaze', 'anilist')
                                   OR episode.air_date IS excluded.air_date
                              THEN episode.air_at END,
                air_source = CASE WHEN episode.air_source IN ('tvmaze', 'anilist')
                                       OR episode.air_date IS excluded.air_date
                                  THEN episode.air_source END,
                air_date = CASE WHEN episode.air_source IN ('tvmaze', 'anilist')
                                THEN episode.air_date ELSE excluded.air_date END,
                runtime = excluded.runtime,
                tmdb_vote = excluded.tmdb_vote,
                episode_type = excluded.episode_type",
        )
        .bind(title_id)
        .bind(e.season_number)
        .bind(e.episode_number)
        .bind(e.tmdb_episode_id)
        .bind(&e.name)
        .bind(&e.overview)
        .bind(&e.still_path)
        .bind(&e.air_date)
        .bind(e.runtime)
        .bind(e.tmdb_vote)
        .bind(&e.episode_type)
        .bind(&now)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    Ok(())
}

/// (season, episode, TMDB's id, name, synopsis, still, day, minutes, score,
/// type, who dates it)
type KeptEpisode = (
    i64,
    i64,
    Option<i64>,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<i64>,
    Option<f64>,
    Option<String>,
    Option<String>,
);

/// The episodes that are not kept as they are here. Opening a season lists it
/// again, almost always as it was, and writing three thousand unchanged rows
/// held every other write up.
async fn changed_episodes<'e>(
    pool: &SqlitePool,
    title_id: i64,
    episodes: &'e [EpisodeInfo],
) -> AppResult<Vec<&'e EpisodeInfo>> {
    let seasons = episodes.iter().map(|e| e.season_number);
    let (Some(first), Some(last)) = (seasons.clone().min(), seasons.max()) else {
        return Ok(Vec::new());
    };
    let kept: Vec<KeptEpisode> = sqlx::query_as(
        "SELECT season_number, episode_number, tmdb_episode_id, name, overview, still_path,
                air_date, runtime, tmdb_vote, episode_type, air_source
           FROM episode WHERE title_id = ? AND season_number BETWEEN ? AND ?",
    )
    .bind(title_id)
    .bind(first)
    .bind(last)
    .fetch_all(pool)
    .await?;
    let kept: std::collections::HashMap<(i64, i64), KeptEpisode> =
        kept.into_iter().map(|row| ((row.0, row.1), row)).collect();
    Ok(episodes
        .iter()
        .filter(|e| {
            let Some(k) = kept.get(&(e.season_number, e.episode_number)) else {
                return true;
            };
            // A day AniList or TVmaze gave stands whatever this listing says.
            let theirs = matches!(k.10.as_deref(), Some("tvmaze" | "anilist"));
            k.2 != e.tmdb_episode_id
                || k.3 != e.name
                || k.4 != e.overview
                || k.5 != e.still_path
                || (!theirs && k.6 != e.air_date)
                || k.7 != e.runtime
                || k.8 != e.tmdb_vote
                || k.9 != e.episode_type
        })
        .collect())
}

/// Make sure a show's episodes are listed, from its provider, before
/// anything ticks one. `detail` saves reading it again when the caller has it.
pub async fn ensure_episodes(
    state: &AppState,
    title_id: i64,
    detail: Option<&Value>,
) -> AppResult<()> {
    // Episodes arrive a season at a time (opening a season lists it), so a
    // show with some listed is not a show with all of them: a season missing
    // here would be left out of "every episode".
    let have: Vec<(i64, i64)> = sqlx::query_as(
        "SELECT season_number, COUNT(*) FROM episode WHERE title_id = ? GROUP BY season_number",
    )
    .bind(title_id)
    .fetch_all(&state.pool)
    .await?;
    let loaded;
    let detail = match detail {
        Some(detail) => detail,
        None => {
            loaded = load(state, title_id).await?.1;
            &loaded
        }
    };
    // No provider has answered for it: the episodes Frog has are all there
    // are for now, and nothing here is a reason to refuse a tick.
    if only_kept(detail) {
        return Ok(());
    }
    let short = seasons_to_list(&models::seasons(detail), &have);
    if short.is_empty() {
        return Ok(());
    }
    sync_seasons(state, title_id, &short).await
}

/// The seasons of a show that have fewer episodes stored than the provider
/// lists for them, specials included.
pub fn seasons_to_list(seasons: &[models::SeasonSummary], have: &[(i64, i64)]) -> Vec<i64> {
    seasons
        .iter()
        .filter(|s| s.episode_count > 0)
        .filter(|s| {
            let stored = have
                .iter()
                .find(|h| h.0 == s.season_number)
                .map_or(0, |h| h.1);
            stored < s.episode_count
        })
        .map(|s| s.season_number)
        .collect()
}

/// Pull every season of a show into the local episode table. Used when a show
/// is added, so progress and "up next" work without opening each season. A
/// title from AniList has its episodes from AniList, with its detail.
pub async fn sync_all_seasons(state: &AppState, title_id: i64, detail: &Value) -> AppResult<()> {
    let all: Vec<i64> = models::seasons(detail)
        .iter()
        .map(|s| s.season_number)
        .collect();
    sync_seasons(state, title_id, &all).await
}

/// The seasons whose episodes can still change: the last two regular
/// seasons TMDB lists, because a season announced with nothing in it yet
/// can stand after the one airing. Older seasons are read as kept.
pub fn live_seasons(seasons: &[models::SeasonSummary]) -> Vec<i64> {
    let mut regular: Vec<i64> = seasons
        .iter()
        .map(|s| s.season_number)
        .filter(|&n| n > 0)
        .collect();
    regular.sort_unstable();
    regular.dedup();
    let from = regular.len().saturating_sub(2);
    regular.split_off(from)
}

/// A show read again by the worker, straight from its provider: the detail
/// and the seasons that can still change are asked of TMDB whatever was kept
/// from a page view, so a new episode, or a day TMDB moved, is here within
/// one refresh. Fails only when nothing answered.
pub async fn refresh_show(state: &AppState, title_id: i64) -> AppResult<()> {
    let source = primary(&state.pool, title_id).await?;
    let detail = match &source {
        Some(source @ ExternalId::Tmdb { id, .. }) => {
            state.tmdb.expire_tv(*id).await;
            let (found, detail) = ensure(state, source).await?;
            if found != title_id {
                return Err(AppError::Other(anyhow::anyhow!(
                    "title {title_id}'s provider names title {found}"
                )));
            }
            if only_kept(&detail) {
                return Err(AppError::Other(anyhow::anyhow!(
                    "no provider answered for title {title_id}"
                )));
            }
            let live = live_seasons(&models::seasons(&detail));
            state.tmdb.expire_seasons(*id, &live).await;
            detail
        }
        _ => load_answered(state, title_id).await?.1,
    };
    sync_all_seasons(state, title_id, &detail).await
}

/// Pull these seasons of a show into the local episode table.
async fn sync_seasons(state: &AppState, title_id: i64, seasons: &[i64]) -> AppResult<()> {
    let Some(ExternalId::Tmdb { id: tmdb_id, .. }) = primary(&state.pool, title_id).await? else {
        return Ok(());
    };
    for &season in seasons {
        let payload = match state.tmdb.season(tmdb_id, season).await {
            Ok(v) => v,
            Err(e) => {
                tracing::warn!(season, error = %e, "season sync skipped");
                continue;
            }
        };
        let episodes = models::episodes_of_season(&payload);
        upsert_episodes(&state.pool, title_id, &episodes).await?;
    }
    Ok(())
}

/// (season, episode, name, overview, still, air date, runtime)
type LocalEpisodeRow = (
    i64,
    i64,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<i64>,
);

/// A season of a title as stored: what a title from AniList shows, having no
/// TMDB season to read.
pub async fn stored_episodes(
    pool: &SqlitePool,
    title_id: i64,
    season: i64,
) -> AppResult<Vec<EpisodeInfo>> {
    let rows: Vec<LocalEpisodeRow> = sqlx::query_as(
        "SELECT season_number, episode_number, name, overview, still_path, air_date, runtime
           FROM episode WHERE title_id = ? AND season_number = ?
          ORDER BY episode_number",
    )
    .bind(title_id)
    .bind(season)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|r| EpisodeInfo {
            season_number: r.0,
            episode_number: r.1,
            tmdb_episode_id: None,
            name: r.2,
            overview: r.3,
            still_path: r.4,
            air_date: r.5,
            runtime: r.6,
            tmdb_vote: None,
            episode_type: None,
        })
        .collect())
}

/// The episode a show airs next, for anyone reading its page.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Coming {
    pub season: i64,
    pub episode: i64,
    pub name: Option<String>,
    /// The day it airs: the listed episode's, which `airtime` keeps right,
    /// else the day the provider gave with the title.
    pub air_date: String,
    /// The moment, as UTC, when one is known.
    pub air_at: Option<String>,
}

/// season, episode, the title's day for it, then the listed episode's name,
/// day and moment.
type ComingRow = (
    Option<i64>,
    Option<i64>,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
);

/// What a show airs next, from what was kept when its detail was last read
/// (`next_air_*`), with the listed episode's own day and moment when Frog
/// lists its episodes. None once that day is behind us: the detail is read
/// again within hours for a show that is airing, and until then an old day
/// is not what comes next.
pub async fn coming(pool: &SqlitePool, title_id: i64) -> AppResult<Option<Coming>> {
    let row: Option<ComingRow> = sqlx::query_as(
        "SELECT t.next_air_season, t.next_air_episode, t.next_air_date,
                e.name, e.air_date, e.air_at
           FROM title t
           LEFT JOIN episode e ON e.title_id = t.id
                AND e.season_number = t.next_air_season
                AND e.episode_number = t.next_air_episode
          WHERE t.id = ?",
    )
    .bind(title_id)
    .fetch_optional(pool)
    .await?;
    let Some((Some(season), Some(episode), day, name, listed_day, air_at)) = row else {
        return Ok(None);
    };
    let Some(air_date) = listed_day.or(day) else {
        return Ok(None);
    };
    // A day's slack, so the day is not over for someone west of UTC.
    let earliest = (Utc::now() - chrono::Duration::days(1))
        .format("%Y-%m-%d")
        .to_string();
    if air_date < earliest {
        return Ok(None);
    }
    Ok(Some(Coming {
        season,
        episode,
        name: name.filter(|n| !n.trim().is_empty()),
        air_date,
        air_at,
    }))
}

/// Send a title's address to another's, for good: what accounts kept of it
/// has been moved already.
pub async fn merge_title(pool: &SqlitePool, from: i64, to: i64) -> AppResult<()> {
    sqlx::query("UPDATE title SET merged_into = ? WHERE id = ? AND merged_into IS NULL")
        .bind(to)
        .bind(from)
        .execute(pool)
        .await?;
    Ok(())
}

/// The title a merged one now points at, if it was merged.
pub async fn merged_into(pool: &SqlitePool, title_id: i64) -> AppResult<Option<i64>> {
    let (moved,): (Option<i64>,) = sqlx::query_as("SELECT merged_into FROM title WHERE id = ?")
        .bind(title_id)
        .fetch_one(pool)
        .await?;
    Ok(moved)
}

/// (title id, kind, primary provider, its id, title, poster, character, actor, actor id)
pub type CastRow = (
    i64,
    String,
    Option<String>,
    Option<String>,
    String,
    Option<String>,
    String,
    Option<String>,
    Option<i64>,
);

/// Characters in the casts of titles this Frog holds whose folded name, or a
/// word of it, starts with `pattern`.
pub async fn characters_named(pool: &SqlitePool, pattern: &str) -> AppResult<Vec<CastRow>> {
    Ok(sqlx::query_as(
        "SELECT t.id, t.kind, x.provider, x.external_id, t.name, t.poster_path,
                c.name, c.actor, c.actor_id
           FROM title_character c
           JOIN title t ON t.id = c.title_id
           LEFT JOIN title_external x ON x.title_id = t.id AND x.is_primary = 1
          WHERE t.merged_into IS NULL
            AND (c.search_name LIKE ?1 || '%' OR c.search_name LIKE '% ' || ?1 || '%')
          ORDER BY t.tmdb_vote IS NULL, c.ord, t.tmdb_vote DESC
          LIMIT 60",
    )
    .bind(pattern)
    .fetch_all(pool)
    .await?)
}

/// The poster of the title a provider id names, when Frog holds it.
pub async fn poster_of(pool: &SqlitePool, id: &ExternalId) -> AppResult<Option<String>> {
    let row: Option<(Option<String>,)> = sqlx::query_as(
        "SELECT t.poster_path FROM title_external x JOIN title t ON t.id = x.title_id
          WHERE x.provider = ? AND x.external_id = ?",
    )
    .bind(id.provider())
    .bind(id.key())
    .fetch_optional(pool)
    .await?;
    Ok(row.and_then(|p| p.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_show_with_one_season_listed_still_lists_the_rest() {
        let season = |n: i64, count: i64| models::SeasonSummary {
            season_number: n,
            name: format!("Season {n}"),
            episode_count: count,
            poster_path: None,
            air_date: None,
            overview: None,
        };
        let seasons = [season(0, 2), season(1, 10), season(2, 10), season(3, 0)];
        // Opening the page listed season 1; the rest were never asked for.
        assert_eq!(seasons_to_list(&seasons, &[(1, 10)]), [0, 2]);
        // A season TMDB has since added an episode to is listed again.
        assert_eq!(seasons_to_list(&seasons, &[(0, 2), (1, 9), (2, 10)]), [1]);
        assert!(seasons_to_list(&seasons, &[(0, 2), (1, 10), (2, 10)]).is_empty());
    }

    #[test]
    fn provider_ids_read_back_as_written() {
        for id in [
            ExternalId::tmdb("movie", 550),
            ExternalId::tmdb("tv", 1399),
            ExternalId::AniList(21),
            ExternalId::Imdb("tt0113277".into()),
            ExternalId::OpenLibrary(82563),
            ExternalId::Isbn("9780747532699".into()),
        ] {
            assert_eq!(
                ExternalId::parse(id.provider(), &id.key()),
                Some(id.clone())
            );
        }
        assert_eq!(ExternalId::tmdb("tv", 1399).key(), "tv/1399");
        assert_eq!(ExternalId::OpenLibrary(82563).key(), "OL82563W");
    }

    #[test]
    fn malformed_provider_ids_are_refused() {
        for (provider, key) in [
            ("tmdb", "1399"),
            ("tmdb", "book/1"),
            ("tmdb", "tv/-21"),
            ("anilist", "-21"),
            ("anilist", "x"),
            ("imdb", "0113277"),
            ("tvdb", "81189"),
            ("openlibrary", "OL82563M"),
            ("openlibrary", "82563"),
            ("openlibrary", "OL0W"),
            ("isbn", "978074753269"),
        ] {
            assert_eq!(ExternalId::parse(provider, key), None, "{provider} {key}");
        }
    }

    #[test]
    fn accent_falls_back_to_the_default_theme_colour() {
        assert_eq!(parse_accent(None), Palette::default());
        assert_eq!(parse_accent(Some("not json")), Palette::default());
        let custom = r##"{"accent":"#ff0000","shade":"#100000","tint":"#ffcccc"}"##;
        assert_eq!(parse_accent(Some(custom)).accent, "#ff0000");
    }

    #[test]
    fn genres_survive_a_malformed_column() {
        assert_eq!(
            parse_genres("[\"Drama\",\"Crime\"]"),
            vec!["Drama", "Crime"]
        );
        assert!(parse_genres("").is_empty());
    }

    #[test]
    fn a_titles_own_ids_come_before_those_merged_into_it() {
        let mut x = Externals::default();
        x.add(ExternalId::tmdb("tv", 1), true);
        x.add(ExternalId::AniList(5), false);
        x.add(ExternalId::tmdb("tv", 2), false);
        x.add(ExternalId::AniList(5), false);
        assert_eq!(x.primary, Some("tmdb"));
        assert_eq!(x.tmdb.map(|t| t.id), Some(1));
        assert_eq!(x.anilist, vec![5]);
    }
}
