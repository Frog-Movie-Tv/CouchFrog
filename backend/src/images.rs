//! The picture cache: posters, backdrops, stills and AniList's covers, kept in
//! SQLite (`image_cache`) so a second viewing never leaves the server.
//!
//! Each picture is keyed by size and path (`w342/abc.jpg`, `anilist/media/…`,
//! `crunchyroll/…`) and only fetched from a fixed list of hosts and sizes, so
//! the cache cannot become an open relay.
//!
//! It is held to a budget. The worker drops pictures nobody has looked at
//! for `MAX_IDLE_DAYS`, then, if the cache is still over `budget_bytes()`
//! (`FROG_IMAGE_CACHE_MB`, 512 by default), the least recently served until
//! it is back under nine tenths of it. A dropped picture is fetched again the
//! next time a page needs it. Nothing else lives in the table, so nothing
//! else can go. SQLite reuses the freed pages for new pictures; the file
//! itself does not shrink.

use crate::clock::Stamp;
use crate::timing::Timed;
use axum::http::header;
use chrono::{DateTime, Duration, Utc};
use sqlx::SqlitePool;

use crate::error::{AppError, AppResult};
use crate::state::AppState;

/// Sizes we are willing to proxy. A whitelist keeps the cache table bounded and
/// stops the endpoint becoming an open image relay.
const SIZES: [&str; 9] = [
    "w92", "w154", "w185", "w300", "w342", "w500", "w780", "w1280", "original",
];

/// What the bytes are, from their first few, never from what the browser
/// claims. Only plain raster formats: no SVG, which can carry script.
pub fn sniff(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("image/png")
    } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("image/jpeg")
    } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        Some("image/gif")
    } else if bytes.len() > 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        Some("image/webp")
    } else {
        None
    }
}

/// From this size up a PNG is looked at again: AniList sends some covers as
/// PNGs of half a megabyte, where the same picture as a JPEG is a tenth of
/// that. A front page of them was nine megabytes of pictures.
const HEAVY_PNG: usize = 120 * 1024;

/// The same picture, lighter: a heavy PNG with nothing see-through in it
/// becomes a JPEG. Anything else, and anything that would not get smaller,
/// comes back as it went in. A logo keeps its transparency this way.
pub fn slim(content_type: String, bytes: Vec<u8>) -> (String, Vec<u8>) {
    if bytes.len() < HEAVY_PNG || sniff(&bytes) != Some("image/png") {
        return (content_type, bytes);
    }
    let Ok(picture) = image::load_from_memory_with_format(&bytes, image::ImageFormat::Png) else {
        return (content_type, bytes);
    };
    let see_through =
        picture.color().has_alpha() && picture.to_rgba8().pixels().any(|pixel| pixel.0[3] < 255);
    if see_through {
        return (content_type, bytes);
    }
    let mut lighter = Vec::new();
    let encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut lighter, 82);
    if picture.to_rgb8().write_with_encoder(encoder).is_err() || lighter.len() >= bytes.len() {
        return (content_type, bytes);
    }
    ("image/jpeg".to_string(), lighter)
}

/// A picture no wider than `width`, as a JPEG. One that is already that
/// narrow, has something see-through in it, or is no JPEG or PNG comes back
/// through `slim` instead, which leaves it alone unless it is a heavy PNG.
pub fn fit(content_type: String, bytes: Vec<u8>, width: u32) -> (String, Vec<u8>) {
    let Ok(picture) = image::load_from_memory(&bytes) else {
        return (content_type, bytes);
    };
    let see_through =
        picture.color().has_alpha() && picture.to_rgba8().pixels().any(|pixel| pixel.0[3] < 255);
    if picture.width() <= width || see_through {
        return slim(content_type, bytes);
    }
    let height =
        (u64::from(picture.height()) * u64::from(width) / u64::from(picture.width())).max(1) as u32;
    let narrower = picture
        .resize_exact(width, height, image::imageops::FilterType::CatmullRom)
        .to_rgb8();
    let mut lighter = Vec::new();
    let encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut lighter, 82);
    if narrower.write_with_encoder(encoder).is_err() || lighter.len() >= bytes.len() {
        return slim(content_type, bytes);
    }
    ("image/jpeg".to_string(), lighter)
}

/// Pictures are remade as many at a time as there are cores. Opened, a cover
/// is every pixel at four bytes, and a page of comics once opened thirty at
/// once and ran a small server out of memory; more than one a core would not
/// be sooner anyway. The rest wait their turn as small files.
static REMAKING: std::sync::LazyLock<tokio::sync::Semaphore> = std::sync::LazyLock::new(|| {
    let cores = std::thread::available_parallelism().map_or(1, usize::from);
    tokio::sync::Semaphore::new(cores.min(REMAKING_MOST))
});

/// The most pictures open at once, however many cores there are.
const REMAKING_MOST: usize = 4;

/// `make` on one picture, in its turn and off the async threads: decoding a
/// cover takes long enough to hold up other requests. The picture as it came
/// if that fails.
async fn remade(
    content_type: String,
    bytes: Vec<u8>,
    make: impl FnOnce(String, Vec<u8>) -> (String, Vec<u8>) + Send + 'static,
) -> (String, Vec<u8>) {
    let turn = REMAKING.acquire().await;
    let (kept_type, kept) = (content_type.clone(), bytes.clone());
    // The turn goes with the work: a request given up on does not stop it.
    tokio::task::spawn_blocking(move || {
        let _turn = turn;
        make(content_type, bytes)
    })
    .await
    .unwrap_or((kept_type, kept))
}

async fn slimmed(content_type: String, bytes: Vec<u8>) -> (String, Vec<u8>) {
    remade(content_type, bytes, slim).await
}

/// Heavy PNGs kept before `slim` existed and looked at since this process
/// started, so one that cannot be made lighter is tried once, not on every
/// view.
static LOOKED_AT: std::sync::Mutex<Option<std::collections::HashSet<String>>> =
    std::sync::Mutex::new(None);

fn first_look(key: &str) -> bool {
    let mut seen = LOOKED_AT.lock().unwrap_or_else(|e| e.into_inner());
    seen.get_or_insert_with(Default::default)
        .insert(key.to_string())
}

/// A picture nobody has looked at for this long goes, whatever the budget.
pub const MAX_IDLE_DAYS: i64 = 180;

/// Serving a picture marks it at most this often, so reading a page is not a
/// write per poster.
const TOUCH_HOURS: i64 = 24;

/// How large the cache may grow, from `FROG_IMAGE_CACHE_MB` (64 at least).
pub fn budget_bytes() -> i64 {
    static BUDGET: std::sync::OnceLock<i64> = std::sync::OnceLock::new();
    *BUDGET.get_or_init(|| {
        let mb = std::env::var("FROG_IMAGE_CACHE_MB")
            .ok()
            .and_then(|v| v.trim().parse::<i64>().ok())
            .unwrap_or(512)
            .max(64);
        mb * 1024 * 1024
    })
}

/// The one cover that comes with the app, as a picture path.
pub const INVINCIBLE_13: &str = "own/invincible-13";

/// Fetch through our own origin, with a SQLite-backed cache.
///
/// Going through the backend instead of hotlinking image.tmdb.org buys three
/// things: the service worker can cache posters for offline, the canvas can
/// read pixels without CORS, and a second viewing never hits TMDB at all.
pub async fn cached_image(
    state: &AppState,
    size: &str,
    path: &str,
) -> AppResult<(String, Vec<u8>)> {
    // A `?` or `#` after the name is the same picture at its host and a new
    // key here: asked for with a counter after it, one cover filled the disk.
    if path.contains(['?', '#', '\\']) {
        return Err(AppError::BadRequest("bad image path".into()));
    }
    if size == "anilist" {
        let path = format!("/{}", path.trim_start_matches('/'));
        return anilist_image(state, &path).await;
    }
    if !SIZES.contains(&size) {
        return Err(AppError::BadRequest(format!(
            "unsupported image size {size}"
        )));
    }
    // Titles TMDB does not have carry AniList's pictures, under the same
    // sizes as TMDB's so every page asks for them the same way.
    let trimmed = path.trim_start_matches('/');
    if let Some(rest) = trimmed.strip_prefix("anilist/") {
        let path = format!("/{}", cover_size(rest, size));
        return match fit_width(size).filter(|_| path.contains("/cover/")) {
            Some(width) => fitted_cover(state, &path, width).await,
            None => anilist_image(state, &path).await,
        };
    }
    if let Some(rest) = trimmed.strip_prefix("crunchyroll/") {
        if rest.contains("..") {
            return Err(AppError::BadRequest("bad image path".into()));
        }
        return remote_image(
            state,
            &format!("crunchyroll/{rest}"),
            &format!("https://img1.ak.crunchyroll.com/{rest}"),
        )
        .await;
    }
    if trimmed == INVINCIBLE_13 {
        let bytes = include_bytes!("volumes/invincible-13.jpg").to_vec();
        return Ok(("image/jpeg".into(), bytes));
    }
    // Book covers from Open Library, by the cover's number. A small card
    // takes its middle size, anything larger the large one. Open Library
    // sends the picture on from its archive, which the client follows.
    if let Some(rest) = trimmed.strip_prefix("openlibrary/") {
        let Some(cover) = rest.parse::<i64>().ok().filter(|c| *c > 0) else {
            return Err(AppError::BadRequest("bad image path".into()));
        };
        let letter = if matches!(size, "w92" | "w154" | "w185") {
            'M'
        } else {
            'L'
        };
        let base = state.config.books.covers_url.trim_end_matches('/');
        let found = remote_image(
            state,
            &format!("openlibrary/{cover}-{letter}"),
            &format!("{base}/b/id/{cover}-{letter}.jpg?default=false"),
        )
        .await?;
        // Anyone can upload a cover there, and some are no cover at all.
        if !cover_shaped(&found.1) {
            return Err(AppError::NotFound("no such picture".into()));
        }
        return Ok(found);
    }
    // Book covers from Hardcover, by their path on its picture host. Its
    // readers upload them, so a picture that is no cover is refused, as
    // Open Library's are. Hardcover keeps a cover in one size, as it was
    // uploaded (250 kB is common, a megabyte not rare), so it is made as
    // wide as what asked for it: a row of a series' books was megabytes.
    if let Some(rest) = trimmed.strip_prefix("hardcover/") {
        if rest.is_empty() || rest.contains("..") {
            return Err(AppError::BadRequest("bad image path".into()));
        }
        let base = state
            .config
            .books
            .hardcover
            .as_ref()
            .map_or("https://assets.hardcover.app", |h| h.assets_url.as_str());
        let key = format!("hardcover/{rest}");
        let url = format!("{}/{rest}", base.trim_end_matches('/'));
        let found = match cover_width(size) {
            Some(width) => fitted(state, &key, &url, width).await?,
            None => remote_image(state, &key, &url).await?,
        };
        if !cover_shaped(&found.1) {
            return Err(AppError::NotFound("no such picture".into()));
        }
        return Ok(found);
    }
    // Comic covers from Metron, by their path on its picture host, made as
    // wide as what asked for them: Metron keeps each cover full size.
    if let Some(rest) = trimmed.strip_prefix("metron/") {
        if rest.is_empty() || rest.contains("..") {
            return Err(AppError::BadRequest("bad image path".into()));
        }
        let key = format!("metron/{rest}");
        let url = format!("https://static.metron.cloud/{rest}");
        return match cover_width(size) {
            Some(width) => fitted(state, &key, &url, width).await,
            None => remote_image(state, &key, &url).await,
        };
    }
    let path = if path.starts_with('/') {
        path.to_string()
    } else {
        format!("/{path}")
    };
    if path.contains("..") {
        return Err(AppError::BadRequest("bad image path".into()));
    }

    let key = format!("{size}{path}");
    if let Some(found) = hit(&state.pool, &key).await? {
        return Ok(found);
    }
    let (content_type, bytes) = state.tmdb.fetch_image(size, &path).await?;
    keep(&state.pool, &key, &content_type, &bytes).await;
    Ok((content_type, bytes))
}

/// How narrow and how wide a book's cover is, as width over height. Books
/// run from about 0.55 (a tall pocket) to 1.3 (a picture book lying down).
const COVER_NARROWEST: f64 = 0.5;
const COVER_WIDEST: f64 = 1.6;

/// Whether a picture has the shape of a book's cover. Open Library's covers
/// are uploaded by its readers, and a screenshot of a phone (a post about
/// the book, twice as tall as wide) or a scan of two open pages was shown as
/// one. Only the picture's header is read. One that cannot be read is left
/// to the browser.
fn cover_shaped(bytes: &[u8]) -> bool {
    let size = image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .ok()
        .and_then(|reader| reader.into_dimensions().ok());
    match size {
        Some((width, height)) if height > 0 => {
            let shape = f64::from(width) / f64::from(height);
            (COVER_NARROWEST..=COVER_WIDEST).contains(&shape)
        }
        _ => true,
    }
}

/// AniList keeps a cover in three sizes, in three folders with the same
/// file name: the smallest that is sharp at the size asked for.
fn cover_size(path: &str, size: &str) -> String {
    let folder = match size {
        "w92" => "small",
        "w154" | "w185" => "medium",
        _ => return path.to_string(),
    };
    path.replacen("/cover/large/", &format!("/cover/{folder}/"), 1)
}

/// Pictures from AniList's CDN, kept the same way: covers, banners, people
/// and the icons of streaming sites. Only those folders, so this is no
/// general relay either.
async fn anilist_image(state: &AppState, path: &str) -> AppResult<(String, Vec<u8>)> {
    let url = anilist_url(path)?;
    remote_image(state, &format!("anilist{path}"), &url).await
}

/// Where AniList keeps `path`, refused outside the folders Frog shows.
fn anilist_url(path: &str) -> AppResult<String> {
    let allowed = ["/character/", "/staff/", "/media/", "/link/"]
        .iter()
        .any(|folder| path.starts_with(folder));
    if !allowed || path.contains("..") {
        return Err(AppError::BadRequest("bad image path".into()));
    }
    Ok(format!("https://s4.anilist.co/file/anilistcdn{path}"))
}

/// The width a card asks for, where that is narrower than the cover AniList
/// has for it (`cover_size`: 230 across, then 460). AniList has nothing in
/// between, its 460 is 130 to 150 kB and its 230 up to 50: thirty cards of
/// them were three megabytes.
fn fit_width(size: &str) -> Option<u32> {
    match size {
        "w154" => Some(154),
        "w185" => Some(185),
        "w300" => Some(300),
        "w342" => Some(342),
        _ => None,
    }
}

/// The width a size asks for, for a host that keeps a cover in one size
/// only (Hardcover). The two widest sizes take the cover as it is.
fn cover_width(size: &str) -> Option<u32> {
    match size {
        "w92" => Some(92),
        "w154" => Some(154),
        "w185" => Some(185),
        "w300" => Some(300),
        "w342" => Some(342),
        "w500" => Some(500),
        "w780" => Some(780),
        _ => None,
    }
}

/// One of AniList's covers, made as wide as the card that shows it.
async fn fitted_cover(state: &AppState, path: &str, width: u32) -> AppResult<(String, Vec<u8>)> {
    let url = anilist_url(path)?;
    fitted(state, &format!("anilist{path}"), &url, width).await
}

/// A cover made `width` wide and kept under a key of its own (`…@342`).
/// The cover as its host sends it is used when it is already kept under
/// `key`, and is not kept for this.
async fn fitted(
    state: &AppState,
    key: &str,
    url: &str,
    width: u32,
) -> AppResult<(String, Vec<u8>)> {
    let whole = key;
    let key = format!("{whole}@{width}");
    if let Some(found) = hit(&state.pool, &key).await? {
        return Ok(found);
    }
    let (content_type, bytes) = match hit(&state.pool, whole).await? {
        Some(kept) => kept,
        None => fetch_remote(state, url).await?,
    };
    let (content_type, bytes) = remade(content_type, bytes, move |kind, whole| {
        fit(kind, whole, width)
    })
    .await;
    keep(&state.pool, &key, &content_type, &bytes).await;
    Ok((content_type, bytes))
}

/// One picture from a fixed host, cached under `key`.
async fn remote_image(state: &AppState, key: &str, url: &str) -> AppResult<(String, Vec<u8>)> {
    if let Some((content_type, bytes)) = hit(&state.pool, key).await? {
        // One kept heavy from before is made lighter the first time it is
        // asked for again, and kept that way.
        if bytes.len() >= HEAVY_PNG && content_type == "image/png" && first_look(key) {
            let before = bytes.len();
            let (content_type, bytes) = slimmed(content_type, bytes).await;
            if bytes.len() < before {
                keep(&state.pool, key, &content_type, &bytes).await;
            }
            return Ok((content_type, bytes));
        }
        return Ok((content_type, bytes));
    }
    let (content_type, bytes) = fetch_remote(state, url).await?;
    let (content_type, bytes) = slimmed(content_type, bytes).await;
    keep(&state.pool, key, &content_type, &bytes).await;
    Ok((content_type, bytes))
}

/// A picture from its own host, as it is there.
async fn fetch_remote(state: &AppState, url: &str) -> AppResult<(String, Vec<u8>)> {
    let resp = state
        .http
        .get(url)
        .timed("images")
        .await
        .map_err(|e| AppError::AniList(e.to_string()))?;
    if !resp.status().is_success() {
        return Err(AppError::NotFound("no such picture".into()));
    }
    let content_type = resp
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .filter(|t| t.starts_with("image/"))
        .unwrap_or("image/jpeg")
        .to_string();
    let bytes = resp
        .bytes()
        .await
        .map_err(|e| AppError::AniList(e.to_string()))?
        .to_vec();
    Ok((content_type, bytes))
}

/// A cached picture, marked as served (at most once a day per picture).
async fn hit(pool: &SqlitePool, key: &str) -> AppResult<Option<(String, Vec<u8>)>> {
    let found: Option<(String, Vec<u8>)> =
        sqlx::query_as("SELECT content_type, bytes FROM image_cache WHERE path = ?")
            .bind(key)
            .fetch_optional(pool)
            .await?;
    if found.is_some() {
        let now = Utc::now();
        if let Err(e) =
            sqlx::query("UPDATE image_cache SET served_at = ? WHERE path = ? AND served_at < ?")
                .bind(now.stamp())
                .bind(key)
                .bind((now - Duration::hours(TOUCH_HOURS)).stamp())
                .execute(pool)
                .await
        {
            tracing::debug!(key, error = %e, "picture not marked as served");
        }
    }
    Ok(found)
}

/// Keep a picture just fetched. A failure only means it is fetched again
/// next time, so it is logged, not raised.
async fn keep(pool: &SqlitePool, key: &str, content_type: &str, bytes: &[u8]) {
    let now = Utc::now().stamp();
    if let Err(e) = sqlx::query(
        "INSERT INTO image_cache (path, content_type, bytes, fetched_at, served_at, size)
         VALUES (?, ?, ?, ?, ?, ?)
         ON CONFLICT (path) DO UPDATE SET
            content_type = excluded.content_type,
            bytes = excluded.bytes,
            fetched_at = excluded.fetched_at,
            served_at = excluded.served_at,
            size = excluded.size",
    )
    .bind(key)
    .bind(content_type)
    .bind(bytes)
    .bind(&now)
    .bind(&now)
    .bind(bytes.len() as i64)
    .execute(pool)
    .await
    {
        tracing::warn!(key, error = %e, "picture not cached");
    }
}

// --- keeping it to its budget -----------------------------------------------------

/// One cached picture, as eviction sees it.
#[derive(Debug, Clone, PartialEq)]
pub struct Cached {
    pub key: String,
    pub size: i64,
    pub served_at: DateTime<Utc>,
}

/// Which pictures to drop, given every picture least recently served first:
/// those idle since before `idle_before`, then more of the oldest until what
/// is left fits in nine tenths of `budget` (so the next few fetches do not
/// tip it over at once). Pure, so the decision is tested on its own.
pub fn plan_eviction(
    oldest_first: &[Cached],
    budget: i64,
    idle_before: DateTime<Utc>,
) -> Vec<String> {
    let mut total: i64 = oldest_first.iter().map(|c| c.size).sum();
    let target = budget / 10 * 9;
    let over = total > budget;
    let mut drop = Vec::new();
    for c in oldest_first {
        let idle = c.served_at < idle_before;
        if !idle && (!over || total <= target) {
            break;
        }
        total -= c.size;
        drop.push(c.key.clone());
    }
    drop
}

/// What one eviction pass did.
#[derive(Debug, Default, PartialEq)]
pub struct Evicted {
    pub pictures: usize,
    pub bytes: i64,
}

/// Bring the cache within its budget. Safe to run at any time and as often
/// as wanted: it only deletes rows it has just read as old, in small
/// batches, each its own statement, so an interrupted pass leaves a smaller
/// cache and the next pass carries on. A picture fetched meanwhile is the
/// newest there is and never chosen.
pub async fn evict(pool: &SqlitePool, budget: i64, now: DateTime<Utc>) -> AppResult<Evicted> {
    let rows: Vec<(String, i64, String)> = sqlx::query_as(
        "SELECT path, COALESCE(size, length(bytes)), COALESCE(served_at, fetched_at)
           FROM image_cache",
    )
    .fetch_all(pool)
    .await?;
    let mut cached: Vec<Cached> = rows
        .into_iter()
        .map(|(key, size, at)| Cached {
            key,
            size,
            // Unreadable dates sort as the oldest there is.
            served_at: DateTime::parse_from_rfc3339(&at)
                .map(|t| t.with_timezone(&Utc))
                .unwrap_or(DateTime::UNIX_EPOCH),
        })
        .collect();
    // Ordered once the dates are read, so one that cannot be read really is
    // the oldest, rather than wherever its text happens to sort.
    cached.sort_by(|a, b| {
        a.served_at
            .cmp(&b.served_at)
            .then_with(|| a.key.cmp(&b.key))
    });
    let plan = plan_eviction(&cached, budget, now - Duration::days(MAX_IDLE_DAYS));
    let mut out = Evicted::default();
    for batch in plan.chunks(200) {
        let marks = vec!["?"; batch.len()].join(",");
        let sql = format!("DELETE FROM image_cache WHERE path IN ({marks})");
        let mut q = sqlx::query(sqlx::AssertSqlSafe(sql));
        for key in batch {
            q = q.bind(key);
        }
        q.execute(pool).await?;
        out.pictures += batch.len();
        out.bytes += cached
            .iter()
            .filter(|c| batch.contains(&c.key))
            .map(|c| c.size)
            .sum::<i64>();
    }
    Ok(out)
}

#[cfg(test)]
mod slim_tests {
    use super::{cover_shaped, fit, fit_width, slim, sniff, HEAVY_PNG};
    use image::{ImageFormat, Rgba, RgbaImage};

    /// However many are asked for together, no more are open than there are
    /// cores, and never more than `REMAKING_MOST`.
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn pictures_are_remade_a_few_at_a_time() {
        use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
        static OPEN: AtomicUsize = AtomicUsize::new(0);
        static MOST: AtomicUsize = AtomicUsize::new(0);
        let asked: Vec<_> = (0..12)
            .map(|_| {
                tokio::spawn(super::remade("image/png".into(), vec![1], |kind, bytes| {
                    MOST.fetch_max(OPEN.fetch_add(1, SeqCst) + 1, SeqCst);
                    std::thread::sleep(std::time::Duration::from_millis(5));
                    OPEN.fetch_sub(1, SeqCst);
                    (kind, bytes)
                }))
            })
            .collect();
        for one in asked {
            assert_eq!(one.await.unwrap().1, vec![1]);
        }
        let cores = std::thread::available_parallelism().map_or(1, usize::from);
        assert!(MOST.load(SeqCst) <= cores.min(super::REMAKING_MOST));
    }

    /// A PNG too noisy to compress, so it is heavy at a small size.
    fn noisy(alpha: u8) -> Vec<u8> {
        noisy_sized(256, 256, alpha)
    }

    fn noisy_sized(width: u32, height: u32, alpha: u8) -> Vec<u8> {
        let mut seed = 7u32;
        let picture = RgbaImage::from_fn(width, height, |_, _| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let [r, g, b, _] = seed.to_be_bytes();
            Rgba([r, g, b, alpha])
        });
        let mut bytes = std::io::Cursor::new(Vec::new());
        picture.write_to(&mut bytes, ImageFormat::Png).unwrap();
        bytes.into_inner()
    }

    #[test]
    fn a_heavy_png_with_nothing_see_through_becomes_a_jpeg() {
        let png = noisy(255);
        assert!(png.len() >= HEAVY_PNG);
        let (content_type, bytes) = slim("image/png".into(), png.clone());
        assert_eq!(content_type, "image/jpeg");
        assert_eq!(sniff(&bytes), Some("image/jpeg"));
        assert!(bytes.len() < png.len());
    }

    #[test]
    fn a_see_through_png_and_a_light_one_stay_as_they_are() {
        let logo = noisy(128);
        let (content_type, bytes) = slim("image/png".into(), logo.clone());
        assert_eq!(
            (content_type.as_str(), bytes.len()),
            ("image/png", logo.len())
        );

        let small = b"\x89PNG\r\n\x1a\nnot much".to_vec();
        let (content_type, bytes) = slim("image/png".into(), small.clone());
        assert_eq!((content_type.as_str(), bytes), ("image/png", small));
    }

    #[test]
    fn a_cover_is_made_as_wide_as_its_card() {
        let cover = noisy_sized(460, 650, 255);
        let (content_type, bytes) = fit("image/png".into(), cover.clone(), 342);
        assert_eq!(content_type, "image/jpeg");
        let fitted = image::load_from_memory(&bytes).unwrap();
        assert_eq!((fitted.width(), fitted.height()), (342, 483));
        assert!(bytes.len() < cover.len());

        // Already narrow enough: only what `slim` would do.
        let (_, bytes) = fit("image/png".into(), cover.clone(), 500);
        assert_eq!(image::load_from_memory(&bytes).unwrap().width(), 460);
    }

    #[test]
    fn a_screenshot_is_not_a_cover() {
        let picture = |width: u32, height: u32| {
            let mut bytes = std::io::Cursor::new(Vec::new());
            RgbaImage::from_pixel(width, height, Rgba([40, 40, 40, 255]))
                .write_to(&mut bytes, ImageFormat::Png)
                .unwrap();
            bytes.into_inner()
        };
        // A paperback, a tall pocket and a picture book are covers.
        assert!(cover_shaped(&picture(200, 300)));
        assert!(cover_shaped(&picture(165, 290)));
        assert!(cover_shaped(&picture(300, 240)));
        // A phone's screen and two open pages are not.
        assert!(!cover_shaped(&picture(108, 234)));
        assert!(!cover_shaped(&picture(400, 200)));
        // What cannot be read is the browser's to judge.
        assert!(cover_shaped(b"not a picture"));
        // A see-through picture keeps its size and its transparency.
        let logo = noisy_sized(460, 200, 128);
        let (content_type, bytes) = fit("image/png".into(), logo.clone(), 342);
        assert_eq!(
            (content_type.as_str(), bytes.len()),
            ("image/png", logo.len())
        );

        assert_eq!(fit_width("w342"), Some(342));
        assert_eq!(fit_width("w185"), Some(185));
        assert_eq!(fit_width("w500"), None);
        assert_eq!(fit_width("w92"), None);
    }

    #[test]
    fn bytes_that_are_not_a_png_are_left_alone() {
        let junk = vec![0u8; HEAVY_PNG + 1];
        let (content_type, bytes) = slim("image/png".into(), junk.clone());
        assert_eq!(
            (content_type.as_str(), bytes.len()),
            ("image/png", junk.len())
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(day: i64) -> DateTime<Utc> {
        DateTime::UNIX_EPOCH + Duration::days(day)
    }

    fn pic(key: &str, size: i64, day: i64) -> Cached {
        Cached {
            key: key.into(),
            size,
            served_at: at(day),
        }
    }

    #[test]
    fn under_budget_only_idle_pictures_go() {
        let cache = [pic("a", 10, 1), pic("b", 10, 50), pic("c", 10, 300)];
        assert_eq!(plan_eviction(&cache, 1_000, at(10)), vec!["a"]);
        assert!(plan_eviction(&cache, 1_000, at(0)).is_empty());
    }

    #[test]
    fn over_budget_the_least_recently_served_go_until_nine_tenths_fit() {
        let cache = [
            pic("a", 40, 100),
            pic("b", 40, 200),
            pic("c", 40, 300),
            pic("d", 40, 400),
        ];
        // 160 against 100: down to 90 or less means the two oldest go.
        assert_eq!(plan_eviction(&cache, 100, at(0)), vec!["a", "b"]);
        // Exactly at the budget is within it.
        assert!(plan_eviction(&cache, 160, at(0)).is_empty());
    }

    #[test]
    fn an_empty_cache_or_a_huge_budget_drops_nothing() {
        assert!(plan_eviction(&[], 100, at(1_000)).is_empty());
        let cache = [pic("a", 10, 500)];
        assert!(plan_eviction(&cache, i64::MAX, at(10)).is_empty());
    }

    #[test]
    fn one_picture_larger_than_the_budget_goes() {
        let cache = [pic("big", 500, 900)];
        assert_eq!(plan_eviction(&cache, 100, at(0)), vec!["big"]);
    }
}
