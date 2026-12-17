//! What search engines and link previews read: each public page's head,
//! written by the server, the sitemap and robots.txt.
//!
//! The app is a single page that draws itself in the browser, so a crawler
//! or a chat app asking for `/t/12` would otherwise only see the brand's
//! name. The server swaps the brand block of `index.html` (between
//! `<!-- brand` and `<!-- /brand -->`, which `npm run icons` writes) for one
//! about the page: its name, description, picture as an absolute address,
//! canonical address and, for a title, schema.org data.
//!
//! None of it happens without `APP_URL`: an instance with no public address
//! (a laptop, the old hostname) tells every crawler to stay out, as Frog
//! always did. With one, the pages anyone may read are indexed, the rest
//! carry `noindex`, and so does a title the quality gate keeps out of lists.
//! Search is open but says `noindex, follow`: its answers are other pages'.
//! CLAUDE.md's "SEO rules" are what every page's head must hold.

use axum::http::HeaderMap;
use serde_json::{json, Value};
use sqlx::SqlitePool;

use crate::error::AppResult;

/// The pages a visitor may open, as the frontend's `lib/open-pages.ts` has
/// them. Only these are indexed.
const OPEN: &[&str] = &[
    "/search",
    "/t/",
    "/title/",
    "/person/",
    "/studio/",
    "/calendar",
    "/airing",
    "/about",
    "/privacy",
    "/terms",
    "/whats-new",
];

/// The first part of every address the app draws a page for, as in
/// `frontend/src/routes`. Anything else is answered 404, with the app's own
/// not-found page, so a mistyped address is never indexed as a page.
const PAGES_DRAWN: &[&str] = &[
    "about",
    "activity",
    "admin",
    "airing",
    "badges",
    "bookshelf",
    "calendar",
    "diary",
    "events",
    "import",
    "join",
    "library",
    "login",
    "notifications",
    "people",
    "person",
    "privacy",
    "rate",
    "reset",
    "search",
    "settings",
    "shelves",
    "signup",
    "stats",
    "studio",
    "t",
    "terms",
    "title",
    "verify",
    "welcome",
    "whats-new",
];

/// Whether the app has a page at this address, by its first part.
pub fn drawn(path: &str) -> bool {
    let first = path.trim_start_matches('/').split('/').next().unwrap_or("");
    first.is_empty() || PAGES_DRAWN.contains(&first)
}

/// Pages the sitemap names beside the titles: the open pages with words of
/// their own. Search is not one (`FOLLOW_ONLY`).
pub const PAGES: &[&str] = &[
    "/",
    "/calendar",
    "/about",
    "/privacy",
    "/terms",
    "/whats-new",
];

/// Open pages with nothing of their own to index, whatever their query:
/// crawled for their links, never listed. Kept out of the sitemap, and never
/// out of robots.txt, or the noindex would go unread.
const FOLLOW_ONLY: &[&str] = &["/search"];

/// The most a description says, cut at a word.
const DESCRIPTION_MAX: usize = 155;

/// The most one sitemap file may list is 50,000: titles, then the people
/// and studios behind them.
const SITEMAP_TITLES: i64 = 45_000;
const SITEMAP_PEOPLE: i64 = 4_000;
const SITEMAP_STUDIOS: i64 = 500;

pub fn is_open(path: &str) -> bool {
    path == "/"
        || OPEN
            .iter()
            .any(|p| path == p.trim_end_matches('/') || path.starts_with(p))
}

/// The site's own address: `APP_URL` when set, else what the request came
/// to (for links in emails from an instance without one).
pub fn origin(headers: &HeaderMap) -> String {
    if let Some(app) = &crate::brand::links().app {
        return app.clone();
    }
    let read = |name: &str| {
        headers
            .get(name)
            .and_then(|v| v.to_str().ok())
            .map(|v| v.split(',').next().unwrap_or("").trim().to_string())
            .filter(|v| !v.is_empty())
    };
    let host = read("x-forwarded-host")
        .or_else(|| read("host"))
        .unwrap_or_else(|| "localhost".into());
    let proto = read("x-forwarded-proto").unwrap_or_else(|| "http".into());
    format!("{proto}://{host}")
}

/// One page's head.
#[derive(Debug, Default, PartialEq)]
pub struct Head {
    pub title: String,
    pub description: String,
    pub image: Option<String>,
    pub canonical: Option<String>,
    /// og:type: website, video.movie, video.tv_show, book.
    pub kind: &'static str,
    pub data: Option<Value>,
    pub index: bool,
    /// Not indexed, but its links are followed: `noindex, follow`.
    pub follow: bool,
    /// False when there is no such page or title: answered 404.
    pub found: bool,
    /// A title's backdrop and logo, as the app asks for them: what its
    /// first screen is drawn with (`first_pictures`, `title_backdrop`).
    pub backdrop: Option<String>,
    pub logo: Option<String>,
    /// A book's cover: its page draws the cover as the book, and has no
    /// backdrop to arrive with.
    pub cover: Option<String>,
}

/// (kind, name, overview, poster, backdrop, logo, release day, quality tier)
type TitleHead = (
    String,
    String,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
);

/// The head for a path. `app` is `APP_URL`; without it nothing is indexed.
pub async fn head_for(pool: &SqlitePool, path: &str, app: Option<&str>) -> AppResult<Head> {
    let name = crate::brand::NAME;
    let mut head = Head {
        title: name.to_string(),
        // A private page's: every open page has its own, and one that is
        // not there says so below.
        description: format!("Your films, shows, anime, manga and books, kept on {name}."),
        image: app.map(|a| format!("{a}/og.png")),
        canonical: app.map(|a| format!("{a}{}", if path == "/" { "" } else { path })),
        kind: "website",
        data: None,
        index: app.is_some() && is_open(path),
        follow: false,
        found: drawn(path),
        backdrop: None,
        logo: None,
        cover: None,
    };
    if !is_open(path) || !head.found {
        head.canonical = None;
        head.index = false;
    }
    if FOLLOW_ONLY.contains(&path) {
        head.index = false;
        head.follow = true;
    }

    let title_id = path
        .strip_prefix("/t/")
        .and_then(|rest| rest.split('/').next())
        .map(|id| id.parse::<i64>().ok());
    // A provider's address (`/title/movie/603`) is answered with a move to
    // Frog's own page when the title is kept (`moved`); one not kept yet is
    // opened by the page, which has nothing to say before it has.
    if path.starts_with("/title/") {
        head.index = false;
    }
    if let Some(None) = title_id {
        head.found = false;
        head.index = false;
        head.canonical = None;
    }
    if let Some(Some(id)) = title_id {
        let row: Option<TitleHead> = sqlx::query_as(
            "SELECT kind, name, overview, poster_path, backdrop_path, logo_path, release_date,
                    quality_tier
               FROM title WHERE id = ? AND merged_into IS NULL",
        )
        .bind(id)
        .fetch_optional(pool)
        .await?;
        if let Some((kind, title, overview, poster, backdrop, logo, released, tier)) = row {
            head.title = title_line(&title, released.as_deref());
            head.description = title_description(&kind, &title, overview.as_deref());
            // Only the title's own page draws its hero; its watch order, at
            // `/t/{id}/order`, does not.
            if title_page(path) {
                head.backdrop = backdrop.clone().filter(|p| !p.is_empty());
                head.logo = logo.filter(|p| !p.is_empty());
                if kind == "book" && head.backdrop.is_none() {
                    head.cover = poster.clone().filter(|p| !p.is_empty());
                }
            }
            let picture = backdrop.or(poster.clone());
            if let (Some(app), Some(p)) = (app, picture.filter(|p| p.starts_with('/'))) {
                head.image = Some(format!("{app}/img/w780{p}"));
            }
            head.kind = match kind.as_str() {
                "movie" => "video.movie",
                "book" | "manga" => "book",
                _ => "video.tv_show",
            };
            head.index &= !matches!(tier.as_deref(), Some("hidden" | "blocked"));
            let schema = match kind.as_str() {
                "movie" => "Movie",
                "book" | "manga" => "Book",
                _ => "TVSeries",
            };
            let mut data = json!({
                "@context": "https://schema.org",
                "@type": schema,
                "name": title,
                "description": head.description,
            });
            if let Some(day) = released.filter(|d| !d.is_empty()) {
                data["datePublished"] = json!(day);
                if schema == "TVSeries" {
                    data["startDate"] = json!(day);
                }
            }
            add_facts(pool, id, &kind, &mut data).await?;
            if let Some(app) = app {
                head.canonical = Some(format!("{app}/t/{id}"));
                data["url"] = json!(format!("{app}/t/{id}"));
                if let Some(p) = poster.filter(|p| p.starts_with('/')) {
                    data["image"] = json!(format!("{app}/img/w500{p}"));
                }
            }
            head.data = Some(data);
        } else {
            head.index = false;
            head.canonical = None;
            head.found = false;
        }
    } else if let Some(id) = path.strip_prefix("/person/").and_then(numeric) {
        (head.title, head.description) = credited(pool, id, false).await?;
    } else if let Some(id) = path.strip_prefix("/studio/").and_then(numeric) {
        (head.title, head.description) = credited(pool, id, true).await?;
    } else if path == "/" {
        head.title = format!("{name} · {}", crate::brand::TAGLINE);
        head.description = format!(
            "Track every film, show, anime, manga and book in one place. See when new \
             episodes air, rate them, and follow what your friends watch on {name}."
        );
        if let Some(app) = app {
            head.data = Some(json!({
                "@context": "https://schema.org",
                "@type": "WebSite",
                "name": name,
                "url": app,
                "description": head.description,
                "potentialAction": {
                    "@type": "SearchAction",
                    "target": format!("{app}/search?q={{search_term_string}}"),
                    "query-input": "required name=search_term_string",
                },
            }));
        }
    } else if let Some((_, page, about)) = PAGE_HEADS.iter().find(|(p, _, _)| *p == path) {
        head.title = format!("{page} · {name}");
        head.description = about.replace("{name}", name);
        // An old address the app sends on: the page it lands on is the one.
        if path == "/airing" {
            head.canonical = app.map(|a| format!("{a}/calendar"));
        }
    }
    if !head.found {
        head.title = name.to_string();
        head.description = format!("This page isn't on {name}.");
    }
    Ok(head)
}

/// genres_json, season_count, episode_count, runtime
type TitleFacts = (String, Option<i64>, Option<i64>, Option<i64>);

/// What else a title's schema.org data can say from what Frog keeps:
/// genres, seasons and episodes, a film's length, a book's authors. No
/// rating: schema.org's aggregateRating is for ratings this site's own
/// members gave, and those are each member's to keep private.
async fn add_facts(pool: &SqlitePool, id: i64, kind: &str, data: &mut Value) -> AppResult<()> {
    let facts: Option<TitleFacts> = sqlx::query_as(
        "SELECT genres_json, season_count, episode_count, runtime FROM title WHERE id = ?",
    )
    .bind(id)
    .fetch_optional(pool)
    .await?;
    let Some((genres, seasons, episodes, runtime)) = facts else {
        return Ok(());
    };
    let genres = crate::catalog::parse_genres(&genres);
    if !genres.is_empty() {
        data["genre"] = json!(genres);
    }
    match kind {
        "tv" => {
            if let Some(n) = seasons.filter(|n| *n > 0) {
                data["numberOfSeasons"] = json!(n);
            }
            if let Some(n) = episodes.filter(|n| *n > 0) {
                data["numberOfEpisodes"] = json!(n);
            }
        }
        "movie" => {
            if let Some(m) = runtime.filter(|m| *m > 0) {
                data["duration"] = json!(format!("PT{}H{}M", m / 60, m % 60));
            }
        }
        "book" | "manga" => {
            // Shared: credits belong to the title.
            let authors: Vec<(String,)> = sqlx::query_as(
                "SELECT name FROM title_person WHERE title_id = ? AND role = 'creator'
                  ORDER BY ord LIMIT 5",
            )
            .bind(id)
            .fetch_all(pool)
            .await?;
            if !authors.is_empty() {
                data["author"] = json!(authors
                    .into_iter()
                    .map(|(name,)| json!({ "@type": "Person", "name": name }))
                    .collect::<Vec<_>>());
            }
        }
        _ => {}
    }
    Ok(())
}

/// Each named page's name and description. `{name}` is the product's.
const PAGE_HEADS: &[(&str, &str, &str)] = &[
    (
        "/search",
        "Search",
        "Find films, shows, anime, manga and books on {name}, and the people and studios who make them.",
    ),
    (
        "/calendar",
        "Calendar",
        "See when new episodes of shows and anime air, day by day. Upcoming air dates for everything airing, sorted by popularity.",
    ),
    (
        "/airing",
        "Airing",
        "Every show and anime airing this week, day by day, the most popular first.",
    ),
    (
        "/about",
        "About",
        "What {name} is: a free tracker for films, shows, anime, manga and books, with air dates, ratings and friends, and where its data comes from.",
    ),
    (
        "/privacy",
        "Privacy",
        "What {name} keeps about you and why. Your library, diary and notes are yours alone, and you can take them with you or delete them.",
    ),
    (
        "/terms",
        "Terms",
        "The terms for using {name}: your account, what you post, and the film, show and book data it shows from TMDB, AniList and Open Library.",
    ),
    (
        "/whats-new",
        "What's new",
        "Every {name} release and what changed in it, newest first.",
    ),
    (
        "/login",
        "Sign in",
        "Sign in to {name} to keep your library, diary and shelves.",
    ),
    (
        "/signup",
        "Sign up",
        "Make a free {name} account to track films, shows, anime, manga and books.",
    ),
];

fn numeric(rest: &str) -> Option<i64> {
    rest.split('/').next()?.parse().ok()
}

/// Where a page that has moved lives now: a provider's address
/// (`/title/movie/603`, `/title/anilist/21`) for a title Frog keeps, and a
/// title merged into another (`/t/{old}`), both to `/t/{id}` with whatever
/// followed the id. The page answers with a permanent move there, so a
/// crawler reads the title's own page, with its words, instead of a page
/// that moves itself once its scripts run.
pub async fn moved(pool: &SqlitePool, path: &str) -> AppResult<Option<String>> {
    use crate::catalog::ExternalId;
    let id = |raw: &str| raw.parse::<i64>().ok().filter(|n| *n > 0);
    if let Some(rest) = path.strip_prefix("/title/") {
        let mut parts = rest.splitn(3, '/');
        let (Some(kind), Some(Some(n))) = (parts.next(), parts.next().map(id)) else {
            return Ok(None);
        };
        let external = match kind {
            "movie" | "tv" => ExternalId::tmdb(kind, n),
            "anilist" => ExternalId::AniList(n),
            "openlibrary" => ExternalId::OpenLibrary(n),
            "hardcover" => ExternalId::Hardcover(n),
            _ => return Ok(None),
        };
        let tail = parts.next().map(|t| format!("/{t}")).unwrap_or_default();
        return Ok(crate::catalog::find(pool, &external)
            .await?
            .map(|title| format!("/t/{title}{}", tail.trim_end_matches('/'))));
    }
    if let Some(rest) = path.strip_prefix("/t/") {
        let (raw, tail) = rest.split_once('/').unwrap_or((rest, ""));
        let Some(old) = id(raw) else {
            return Ok(None);
        };
        let mut now = old;
        for _ in 0..crate::catalog::MAX_MERGE_HOPS {
            let next: Option<(Option<i64>,)> =
                sqlx::query_as("SELECT merged_into FROM title WHERE id = ?")
                    .bind(now)
                    .fetch_optional(pool)
                    .await?;
            match next {
                Some((Some(n),)) if n != now => now = n,
                _ => break,
            }
        }
        if now != old {
            let tail = if tail.is_empty() {
                String::new()
            } else {
                format!("/{tail}")
            };
            return Ok(Some(format!("/t/{now}{tail}")));
        }
    }
    Ok(None)
}

/// "Name (2014) · CouchFrog", or without the year when there is none: never
/// "()". A title with no name reads as the product's.
fn title_line(title: &str, released: Option<&str>) -> String {
    let name = crate::brand::NAME;
    let title = title.trim();
    if title.is_empty() {
        return name.to_string();
    }
    let year = released
        .and_then(|d| d.get(..4))
        .filter(|y| y.bytes().all(|b| b.is_ascii_digit()));
    match year {
        Some(y) => format!("{title} ({y}) · {name}"),
        None => format!("{title} · {name}"),
    }
}

/// A title's description: its synopsis without markup, cut at a word, or
/// when it has none a line of its own, never empty.
fn title_description(kind: &str, title: &str, overview: Option<&str>) -> String {
    let text = overview.map(plain).unwrap_or_default();
    if !text.is_empty() {
        return shorten(&text, DESCRIPTION_MAX);
    }
    let name = crate::brand::NAME;
    let title = match title.trim() {
        "" => "this title",
        t => t,
    };
    let what = match kind {
        "movie" => "where to watch it, ratings and what your friends think",
        "book" | "manga" => "chapters, ratings and what your friends think",
        _ => "episodes, air dates and what your friends think",
    };
    shorten(
        &format!("Track {title} on {name}: {what}."),
        DESCRIPTION_MAX,
    )
}

/// A person's or a studio's head, from the credits Frog keeps: their name
/// and the titles they are best known for here.
async fn credited(pool: &SqlitePool, tmdb_id: i64, studio: bool) -> AppResult<(String, String)> {
    let name = crate::brand::NAME;
    // Shared: credits belong to titles, not to anyone's account.
    let who: Option<(String,)> = sqlx::query_as(
        "SELECT name FROM title_person
          WHERE tmdb_id = ? AND (role = 'studio') = ?
          LIMIT 1",
    )
    .bind(tmdb_id)
    .bind(studio)
    .fetch_optional(pool)
    .await?;
    let Some((who,)) = who.filter(|(w,)| !w.trim().is_empty()) else {
        return Ok(if studio {
            (
                format!("Studio · {name}"),
                format!("The films and shows this studio made, on {name}."),
            )
        } else {
            (
                format!("Cast and crew · {name}"),
                format!("The films and shows this person made, on {name}."),
            )
        });
    };
    let known: Vec<(String,)> = sqlx::query_as(
        "SELECT t.name FROM title_person p JOIN title t ON t.id = p.title_id
          WHERE p.tmdb_id = ? AND (p.role = 'studio') = ?
            AND t.merged_into IS NULL AND t.quality_tier = 'listable'
          GROUP BY t.id ORDER BY MIN(p.ord), t.id LIMIT 3",
    )
    .bind(tmdb_id)
    .bind(studio)
    .fetch_all(pool)
    .await?;
    let known: Vec<String> = known.into_iter().map(|(t,)| t).collect();
    let made = if studio {
        "made"
    } else {
        "made, and what your friends think"
    };
    let who = who.trim();
    // As many of the titles as fit whole: a list cut off reads as a mistake.
    let long = (1..=known.len()).rev().map(|n| {
        format!(
            "{who} on {name}: known for {}. Every film and show they {made}.",
            in_words(&known[..n])
        )
    });
    let short = (1..=known.len())
        .rev()
        .map(|n| format!("{who} on {name}: known for {}.", in_words(&known[..n])));
    let description = long
        .chain(short)
        .find(|d| d.chars().count() <= DESCRIPTION_MAX)
        .unwrap_or_else(|| format!("Every film and show {who} {made}, on {name}."));
    Ok((
        format!("{who} · {name}"),
        shorten(&description, DESCRIPTION_MAX),
    ))
}

/// "A", "A and B", "A, B and C".
fn in_words(items: &[String]) -> String {
    match items {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

/// Text without markup: AniList's synopses carry `<br>` and `<i>`, and an
/// "(Source: …)" at the end that says nothing about the title.
pub(crate) fn plain(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut in_tag = false;
    for c in text.chars() {
        match c {
            '<' => {
                in_tag = true;
                out.push(' ');
            }
            '>' if in_tag => in_tag = false,
            _ if !in_tag => out.push(c),
            _ => {}
        }
    }
    let out = out
        .replace("&amp;", "&")
        .replace("&quot;", "\"")
        .replace("&#039;", "'")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&nbsp;", " ")
        .replace("&mdash;", "—")
        .replace("&ndash;", "–");
    let mut out = out.split_whitespace().collect::<Vec<_>>().join(" ");
    for open in ["(Source:", "[Source:", "(source:"] {
        if let Some(at) = out.rfind(open) {
            if out[at..].ends_with([')', ']']) {
                out.truncate(at);
            }
        }
    }
    out.trim().to_string()
}

/// At most `max` characters with the ellipsis, cut at a word.
fn shorten(text: &str, max: usize) -> String {
    let text = text.trim();
    if text.chars().count() <= max {
        return text.to_string();
    }
    let cut: String = text.chars().take(max - 1).collect();
    let cut = cut.rsplit_once(' ').map_or(cut.as_str(), |(a, _)| a);
    format!("{}…", cut.trim_end_matches([',', '.', ';', ':', ' ']))
}

pub(crate) fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('"', "&quot;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// The head as markup, to stand in for the brand block.
pub fn render(head: &Head) -> String {
    let name = escape(crate::brand::NAME);
    let mut out = format!(
        "<meta name=\"application-name\" content=\"{name}\" />\n\
         <meta name=\"apple-mobile-web-app-title\" content=\"{name}\" />\n\
         <meta name=\"description\" content=\"{d}\" />\n\
         <meta property=\"og:site_name\" content=\"{name}\" />\n\
         <meta property=\"og:type\" content=\"{k}\" />\n\
         <meta property=\"og:title\" content=\"{t}\" />\n\
         <meta property=\"og:description\" content=\"{d}\" />\n\
         <meta name=\"twitter:card\" content=\"summary_large_image\" />\n\
         <title>{t}</title>\n",
        d = escape(&head.description),
        k = head.kind,
        t = escape(&head.title),
    );
    if let Some(image) = &head.image {
        out.push_str(&format!(
            "<meta property=\"og:image\" content=\"{}\" />\n",
            escape(image)
        ));
    }
    if let Some(canonical) = &head.canonical {
        let c = escape(canonical);
        out.push_str(&format!(
            "<link rel=\"canonical\" href=\"{c}\" />\n<meta property=\"og:url\" content=\"{c}\" />\n"
        ));
    }
    if !head.index {
        let robots = if head.follow {
            "noindex, follow"
        } else {
            "noindex"
        };
        out.push_str(&format!("<meta name=\"robots\" content=\"{robots}\" />\n"));
    }
    if let Some(data) = &head.data {
        // `<` cannot close the script from inside a JSON string once escaped.
        let json = data.to_string().replace('<', "\\u003c");
        out.push_str(&format!(
            "<script type=\"application/ld+json\">{json}</script>\n"
        ));
    }
    out
}

/// Whether a path is a title's own page, `/t/{id}`.
fn title_page(path: &str) -> bool {
    path.strip_prefix("/t/")
        .is_some_and(|id| !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit()))
}

/// What a page's first screen asks the server for, as preload lines for
/// its head. The app asks the same addresses once its scripts have run;
/// asked for by the page itself, the answers are waiting by then, the way
/// `/api/auth/status` is in `app.html`. On a phone that is a round trip
/// less before the page has anything to draw. Only what the page asks on
/// every visit is named: an answer nobody reads is a wasted request, and
/// the browser says so in its console.
///
/// `signed_in` is whether a session cookie came with the request, read or
/// not: one that has run out asks for `/api/home` once and is refused.
pub fn first_asks(path: &str, signed_in: bool) -> String {
    let title = path.strip_prefix("/t/").filter(|_| title_page(path));
    let ask = match (path, title) {
        ("/", _) if signed_in => "/api/home".to_string(),
        ("/", _) => "/api/front".to_string(),
        (_, Some(id)) => format!("/api/t/{id}"),
        _ => return String::new(),
    };
    // Low, like the scripts beside it: the first paint waits for neither.
    format!(
        "<link rel=\"preload\" href=\"{ask}\" as=\"fetch\" crossorigin=\"anonymous\" \
         fetchpriority=\"low\" />\n"
    )
}

/// A picture's address as the app writes it (`img` in `lib/api.ts`).
fn picture(size: &str, path: &str) -> String {
    let slash = if path.starts_with('/') { "" } else { "/" };
    escape(&format!("/img/{size}{slash}{path}"))
}

/// The backdrop's choice of sizes, exactly as the title page's hero offers
/// it, so the browser takes the same file for both and asks for it once.
fn backdrop_sizes(path: &str) -> String {
    format!(
        "{} 780w, {} 1280w",
        picture("w780", path),
        picture("w1280", path)
    )
}

/// A title's backdrop and logo, asked for with the page. The app names
/// them only once it has the title, after every script: on a phone that
/// left the largest picture on the page until last.
pub fn first_pictures(head: &Head) -> String {
    let mut out = String::new();
    if let Some(backdrop) = &head.backdrop {
        out.push_str(&format!(
            "<link rel=\"preload\" as=\"image\" imagesrcset=\"{}\" imagesizes=\"100vw\" \
             fetchpriority=\"high\" />\n",
            backdrop_sizes(backdrop)
        ));
    }
    if let Some(logo) = &head.logo {
        out.push_str(&format!(
            "<link rel=\"preload\" as=\"image\" href=\"{}\" fetchpriority=\"high\" />\n",
            picture("w500", logo)
        ));
    }
    // The same choice of sizes as `BookCover` on the title page, or the
    // browser would ask for the cover twice.
    if let Some(cover) = &head.cover {
        out.push_str(&format!(
            "<link rel=\"preload\" as=\"image\" imagesrcset=\"{} 342w, {} 500w\" \
             imagesizes=\"{BOOK_COVER_SIZES}\" fetchpriority=\"high\" />\n",
            picture("w342", cover),
            picture("w500", cover)
        ));
    }
    out
}

/// How wide a book's page draws its cover, as the page itself says it
/// (`routes/t/[id]/+page.svelte`, `BookCover`'s `sizes`).
const BOOK_COVER_SIZES: &str = "(max-width: 600px) 120px, (max-width: 860px) 170px, 250px";

/// The page's waiting mark, as `app.html` writes it.
const WAITING: &str = "<div id=\"splash\" aria-hidden=\"true\">";

/// A title's page as it arrives: its backdrop under the waiting mark,
/// placed where the hero draws it (`#splash.title` in `app.html`). The page
/// takes over from it once its own copy is ready (`lib/held.ts`), so the
/// largest picture is drawn as soon as it is here rather than after every
/// script. A title without a backdrop, or a page without the mark, is left
/// as it is.
pub fn title_backdrop(html: &str, head: &Head) -> String {
    let Some(backdrop) = &head.backdrop else {
        return html.to_string();
    };
    let Some(at) = html.find(WAITING) else {
        return html.to_string();
    };
    let inside = at + WAITING.len();
    format!(
        "{}<div id=\"splash\" class=\"title\" aria-hidden=\"true\"><img class=\"backdrop\" \
         src=\"{}\" srcset=\"{}\" sizes=\"100vw\" alt=\"\" fetchpriority=\"high\" />{}",
        &html[..at],
        picture("w1280", backdrop),
        backdrop_sizes(backdrop),
        &html[inside..]
    )
}

/// The front page as a visitor gets it: its heading is in the page
/// itself, under the mark, where the app's own will stand. A visitor's
/// front page used to be the mark alone until every script had run, so
/// the largest thing on it was drawn last (4 s on Lighthouse's phone).
/// The app takes this very heading over (`Landing.svelte`), so it is
/// drawn once. A page without the mark is left as it is.
pub fn front_heading(html: &str) -> String {
    let Some(at) = html.find(WAITING) else {
        return html.to_string();
    };
    let inside = at + WAITING.len();
    let Some(close) = html[inside..].find("</div>") else {
        return html.to_string();
    };
    let close = inside + close;
    format!(
        "{}<div id=\"splash\" class=\"front\">{}<h1 class=\"front-title\">{}</h1>{}",
        &html[..at],
        &html[inside..close],
        escape(crate::brand::TAGLINE),
        &html[close..]
    )
}

/// `index.html` with its brand block swapped for `block`. A page built
/// without the markers is served as it is.
pub fn inject(html: &str, block: &str) -> String {
    let (Some(start), Some(end)) = (html.find("<!-- brand"), html.find("<!-- /brand -->")) else {
        return html.to_string();
    };
    let end = end + "<!-- /brand -->".len();
    format!("{}{}{}", &html[..start], block, &html[end..])
}

/// The API's parts that only ever answer an account about itself. Only
/// these are closed to crawlers: a public page asks the rest of `/api/` (a
/// title, search, the front page, Airing) and `/img/` for what it draws,
/// and a crawler that renders the page must be let fetch them.
/// `/api/auth/status` stays open on purpose: every page asks it first.
const PRIVATE_API: &[&str] = &[
    "/api/account",
    "/api/activity",
    "/api/admin",
    "/api/anilist",
    "/api/bookshelf",
    "/api/diary",
    "/api/export",
    "/api/ext",
    "/api/extension",
    "/api/feed",
    "/api/home",
    "/api/import",
    "/api/library",
    "/api/log",
    "/api/me",
    "/api/notifications",
    "/api/profiles",
    "/api/push",
    "/api/recommendations",
    "/api/settings",
    "/api/shelves",
    "/api/stats",
    "/api/undo",
];

/// robots.txt: everything open to read with a public address, the private
/// API named one by one, nothing without one. A page that should not be
/// listed says so in its head instead: blocked here, its noindex goes unread.
pub fn robots(app: Option<&str>) -> String {
    match app {
        Some(app) => {
            let mut out = String::from("User-agent: *\n");
            for path in PRIVATE_API {
                out.push_str(&format!("Disallow: {path}/\nDisallow: {path}$\n"));
            }
            out.push_str(&format!("Allow: /\n\nSitemap: {app}/sitemap.xml\n"));
            out
        }
        None => "User-agent: *\nDisallow: /\n".into(),
    }
}

/// The open pages, every listed title anyone has opened here, and the people
/// and studios credited most across them. Search and every private page
/// stay out.
pub async fn sitemap(pool: &SqlitePool, app: &str) -> AppResult<String> {
    let mut out = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<urlset xmlns=\"http://www.sitemaps.org/schemas/sitemap/0.9\">\n",
    );
    for (loc, changed) in listed(pool, app).await? {
        out.push_str(&format!("<url><loc>{}</loc>", escape(&loc)));
        if let Some(day) = changed {
            out.push_str(&format!("<lastmod>{day}</lastmod>"));
        }
        out.push_str("</url>\n");
    }
    out.push_str("</urlset>\n");
    Ok(out)
}

/// Whether the sitemap names this page among the open ones.
pub fn listed_page(path: &str) -> bool {
    PAGES.contains(&path)
}

/// Every address the sitemap lists, with the day it last changed when
/// known: what `frog indexnow-seed` sends as well.
pub async fn listed(pool: &SqlitePool, app: &str) -> AppResult<Vec<(String, Option<String>)>> {
    let mut out: Vec<(String, Option<String>)> = PAGES
        .iter()
        .map(|page| {
            (
                format!("{app}{}", if *page == "/" { "" } else { page }),
                None,
            )
        })
        .collect();
    let titles: Vec<(i64, Option<String>)> = sqlx::query_as(
        "SELECT id, refreshed_at FROM title
          WHERE merged_into IS NULL AND quality_tier = 'listable'
          ORDER BY id LIMIT ?",
    )
    .bind(SITEMAP_TITLES)
    .fetch_all(pool)
    .await?;
    for (id, refreshed) in titles {
        let day = refreshed
            .as_deref()
            .and_then(|d| d.get(..10))
            .map(str::to_string);
        out.push((format!("{app}/t/{id}"), day));
    }
    // Shared: credits belong to titles. Only the top of a cast counts, so a
    // person here is someone a title is known for.
    let credited = |studio: bool, most: i64| {
        sqlx::query_as::<_, (i64,)>(
            "SELECT p.tmdb_id FROM title_person p JOIN title t ON t.id = p.title_id
              WHERE (p.role = 'studio') = ? AND p.ord < 6 AND p.tmdb_id > 0
                AND t.merged_into IS NULL AND t.quality_tier = 'listable'
              GROUP BY p.tmdb_id ORDER BY COUNT(*) DESC, p.tmdb_id LIMIT ?",
        )
        .bind(studio)
        .bind(most)
        .fetch_all(pool)
    };
    for (id,) in credited(false, SITEMAP_PEOPLE).await? {
        out.push((format!("{app}/person/{id}"), None));
    }
    for (id,) in credited(true, SITEMAP_STUDIOS).await? {
        out.push((format!("{app}/studio/{id}"), None));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_visitors_front_page_brings_its_heading() {
        let page = "<body><div id=\"splash\" aria-hidden=\"true\"><img alt=\"\" /></div><div>app</div></body>";
        let out = front_heading(page);
        assert!(
            out.contains(&format!(
                "<div id=\"splash\" class=\"front\"><img alt=\"\" /><h1 class=\"front-title\">{}</h1></div><div>app</div>",
                escape(crate::brand::TAGLINE)
            )),
            "{out}"
        );
        // A page built some other way is served as it is.
        assert_eq!(front_heading("<body></body>"), "<body></body>");
    }

    #[test]
    fn a_titles_page_brings_its_backdrop_and_asks_for_its_logo() {
        let page = "<body><div id=\"splash\" aria-hidden=\"true\"><img alt=\"\" /></div></body>";
        let head = Head {
            backdrop: Some("/b&d.jpg".into()),
            logo: Some("/logo.png".into()),
            found: true,
            ..Head::default()
        };
        let out = title_backdrop(page, &head);
        assert!(out.starts_with(
            "<body><div id=\"splash\" class=\"title\" aria-hidden=\"true\"><img class=\"backdrop\" \
             src=\"/img/w1280/b&amp;d.jpg\" srcset=\"/img/w780/b&amp;d.jpg 780w, \
             /img/w1280/b&amp;d.jpg 1280w\" sizes=\"100vw\""
        ));
        assert!(out.ends_with("<img alt=\"\" /></div></body>"));
        // The same choice in the head, so the picture is asked for once.
        let asks = first_pictures(&head);
        assert!(asks.contains(
            "imagesrcset=\"/img/w780/b&amp;d.jpg 780w, /img/w1280/b&amp;d.jpg 1280w\" \
             imagesizes=\"100vw\""
        ));
        assert!(asks.contains("href=\"/img/w500/logo.png\""));
        // A book's page has no backdrop: its cover is asked for instead.
        let book = Head {
            cover: Some("/hardcover/edition/1/c.jpg".into()),
            found: true,
            ..Head::default()
        };
        assert!(first_pictures(&book).contains(
            "imagesrcset=\"/img/w342/hardcover/edition/1/c.jpg 342w, \
             /img/w500/hardcover/edition/1/c.jpg 500w\" \
             imagesizes=\"(max-width: 600px) 120px, (max-width: 860px) 170px, 250px\""
        ));
        // Nothing to draw, nothing written.
        let bare = Head::default();
        assert_eq!(title_backdrop(page, &bare), page);
        assert_eq!(first_pictures(&bare), "");
        assert_eq!(title_backdrop("<body></body>", &head), "<body></body>");
    }

    #[test]
    fn a_page_asks_ahead_only_for_what_it_always_reads() {
        assert!(first_asks("/", true).contains("href=\"/api/home\""));
        assert!(first_asks("/", false).contains("href=\"/api/front\""));
        assert!(first_asks("/t/12", false).contains("href=\"/api/t/12\""));
        for none in ["/t/12/more", "/t/abc", "/t/", "/library", "/search"] {
            assert_eq!(first_asks(none, true), "", "{none}");
        }
    }

    #[test]
    fn open_pages_match_the_frontend() {
        for open in [
            "/",
            "/search",
            "/t/12",
            "/person/3",
            "/calendar",
            "/privacy",
        ] {
            assert!(is_open(open), "{open}");
        }
        for closed in ["/library", "/settings", "/people/mihai", "/stats", "/tea"] {
            assert!(!is_open(closed), "{closed}");
        }
    }

    /// Every page the app draws has its first part listed, so none of them
    /// is ever answered 404.
    #[test]
    fn drawn_pages_match_the_frontend() {
        let routes =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../frontend/src/routes");
        let Ok(dirs) = std::fs::read_dir(&routes) else {
            return;
        };
        for dir in dirs.flatten().filter(|d| d.path().is_dir()) {
            let name = dir.file_name().to_string_lossy().to_string();
            assert!(
                PAGES_DRAWN.contains(&name.as_str()),
                "{name} is missing from PAGES_DRAWN"
            );
        }
        for page in ["/", "/t/12", "/title/movie/603", "/people/mihai/badges"] {
            assert!(drawn(page), "{page}");
        }
        for nothing in ["/tea", "/wp-admin", "/.env", "/t-shirts"] {
            assert!(!drawn(nothing), "{nothing}");
        }
    }

    #[test]
    fn the_brand_block_is_swapped_and_nothing_else() {
        let html = "<head><meta charset=\"utf-8\" />\n<!-- brand: x -->\n<title>A</title>\n<!-- /brand -->\n%head%</head>";
        assert_eq!(
            inject(html, "<title>B</title>"),
            "<head><meta charset=\"utf-8\" />\n<title>B</title>\n%head%</head>"
        );
        assert_eq!(inject("<head></head>", "x"), "<head></head>");
    }

    #[test]
    fn a_head_escapes_what_a_title_says() {
        let head = Head {
            title: "Tom & Jerry \"<script>\"".into(),
            description: "a < b".into(),
            kind: "website",
            index: true,
            data: Some(json!({ "name": "</script><script>alert(1)</script>" })),
            ..Head::default()
        };
        let html = render(&head);
        assert!(html.contains("Tom &amp; Jerry &quot;&lt;script&gt;&quot;"));
        assert!(!html.contains("</script><script>"));
        assert!(!html.contains("noindex"));
    }

    #[test]
    fn without_an_address_nothing_is_crawled() {
        assert_eq!(robots(None), "User-agent: *\nDisallow: /\n");
        assert!(robots(Some("https://example.test"))
            .contains("Sitemap: https://example.test/sitemap.xml"));
    }

    #[test]
    fn a_long_overview_is_cut_at_a_word() {
        let text = "word ".repeat(100);
        let short = shorten(&text, 30);
        assert!(short.ends_with('…'));
        assert!(short.chars().count() <= 31);
    }

    #[test]
    fn a_title_names_its_year_only_when_it_has_one() {
        let name = crate::brand::NAME;
        assert_eq!(
            title_line("Dune", Some("2021-10-22")),
            format!("Dune (2021) · {name}")
        );
        assert_eq!(title_line("Dune", None), format!("Dune · {name}"));
        assert_eq!(title_line("Dune", Some("")), format!("Dune · {name}"));
        assert_eq!(title_line("Dune", Some("20")), format!("Dune · {name}"));
        assert!(!title_line("Dune", Some("TBA-")).contains("()"));
        assert_eq!(title_line("  ", Some("2021")), name);
    }

    #[test]
    fn a_title_describes_itself_without_markup_and_never_with_nothing() {
        let d = title_description(
            "tv",
            "Frieren",
            Some("An elf <i>mage</i> &amp; her party.<br><br>(Source: Crunchyroll)"),
        );
        assert_eq!(d, "An elf mage & her party.");
        let long = title_description("movie", "X", Some(&"word ".repeat(80)));
        assert!(long.chars().count() <= DESCRIPTION_MAX);
        assert!(long.ends_with('…'));
        for (kind, overview) in [("tv", None), ("movie", Some("  ")), ("book", Some("<br>"))] {
            let d = title_description(kind, "Code 8", overview);
            assert!(d.starts_with("Track Code 8 on "), "{d}");
            assert!(!d.contains("()"));
        }
        assert!(title_description("tv", "", None).contains("this title"));
    }

    #[test]
    fn every_named_page_says_something_of_its_own() {
        let shared =
            "Track films, shows, anime, manga and books, and see what your friends are watching.";
        for (path, page, about) in PAGE_HEADS {
            let about = about.replace("{name}", crate::brand::NAME);
            assert!(!page.is_empty(), "{path}");
            assert!(about.chars().count() <= DESCRIPTION_MAX, "{path}: {about}");
            assert_ne!(about, shared, "{path}");
            assert_ne!(about, crate::brand::TAGLINE, "{path}");
        }
        let calendar = PAGE_HEADS
            .iter()
            .find(|(p, _, _)| *p == "/calendar")
            .unwrap();
        assert_eq!(calendar.1, "Calendar");
    }

    #[test]
    fn search_is_followed_never_indexed_and_never_listed() {
        let head = Head {
            title: "Search".into(),
            description: "d".into(),
            index: false,
            follow: true,
            found: true,
            ..Head::default()
        };
        assert!(render(&head).contains("<meta name=\"robots\" content=\"noindex, follow\" />"));
        let private = Head {
            follow: false,
            ..head
        };
        assert!(render(&private).contains("content=\"noindex\""));
        assert!(!PAGES.contains(&"/search"));
        // Crawled, so its noindex is read.
        let robots = robots(Some("https://example.test"));
        assert!(!robots.contains("/search"));
        // What a public page draws from is never closed.
        for open in [
            "/api/t/",
            "/api/search",
            "/api/front",
            "/api/airing",
            "/img/",
            "/api/auth",
        ] {
            assert!(!robots.contains(&format!("Disallow: {open}")), "{open}");
        }
        assert!(robots.contains("Disallow: /api/library/\n"));
        assert!(!robots.contains("Disallow: /api/\n"));
        for page in PAGES {
            assert!(
                is_open(page) && drawn(page),
                "{page} is listed but not open"
            );
            assert!(!FOLLOW_ONLY.contains(page), "{page}");
        }
    }

    #[test]
    fn lists_read_as_words() {
        let s = |v: &[&str]| in_words(&v.iter().map(|x| x.to_string()).collect::<Vec<_>>());
        assert_eq!(s(&["A"]), "A");
        assert_eq!(s(&["A", "B"]), "A and B");
        assert_eq!(s(&["A", "B", "C"]), "A, B and C");
    }
}
