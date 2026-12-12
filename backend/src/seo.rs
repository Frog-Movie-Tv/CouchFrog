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

/// Pages the sitemap names beside the titles.
const PAGES: &[&str] = &["/", "/search", "/calendar", "/about", "/privacy", "/terms"];

/// The most titles one sitemap file may list is 50,000.
const SITEMAP_TITLES: i64 = 45_000;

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
    /// False when there is no such page or title: answered 404.
    pub found: bool,
}

/// (kind, name, overview, poster, backdrop, release day, quality tier)
type TitleHead = (
    String,
    String,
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
        description:
            "Track films, shows, anime, manga and books, and see what your friends are watching."
                .into(),
        image: app.map(|a| format!("{a}/og.png")),
        canonical: app.map(|a| format!("{a}{}", if path == "/" { "" } else { path })),
        kind: "website",
        data: None,
        index: app.is_some() && is_open(path),
        found: drawn(path),
    };
    if !is_open(path) || !head.found {
        head.canonical = None;
        head.index = false;
    }

    let mut title_id = path
        .strip_prefix("/t/")
        .and_then(|rest| rest.split('/').next())
        .map(|id| id.parse::<i64>().ok());
    // A provider's address (`/title/movie/603`) opens Frog's own page, so it
    // reads as that page, and names it as the one to index.
    if let Some(rest) = path.strip_prefix("/title/") {
        let mut parts = rest.split('/');
        if let (Some(kind), Some(tmdb)) = (parts.next(), parts.next()) {
            let kind = if kind == "movie" { "movie" } else { "tv" };
            let found: Option<(i64,)> = sqlx::query_as(
                "SELECT t.id FROM title_external x JOIN title t ON t.id = x.title_id
                  WHERE x.provider = 'tmdb' AND x.external_id = ? AND t.kind = ?
                    AND t.merged_into IS NULL",
            )
            .bind(tmdb)
            .bind(kind)
            .fetch_optional(pool)
            .await?;
            match found {
                Some((id,)) => title_id = Some(Some(id)),
                // Not kept here yet: the page fetches it, but has nothing to say now.
                None => head.index = false,
            }
        }
    }
    if let Some(None) = title_id {
        head.found = false;
        head.index = false;
        head.canonical = None;
    }
    if let Some(Some(id)) = title_id {
        let row: Option<TitleHead> = sqlx::query_as(
            "SELECT kind, name, overview, poster_path, backdrop_path, release_date, quality_tier
               FROM title WHERE id = ? AND merged_into IS NULL",
        )
        .bind(id)
        .fetch_optional(pool)
        .await?;
        if let Some((kind, title, overview, poster, backdrop, released, tier)) = row {
            let year = released.as_deref().and_then(|d| d.get(..4));
            head.title = match year {
                Some(y) => format!("{title} ({y}) · {name}"),
                None => format!("{title} · {name}"),
            };
            if let Some(text) = overview.filter(|o| !o.trim().is_empty()) {
                head.description = shorten(&text, 200);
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
            if let Some(day) = released {
                data["datePublished"] = json!(day);
            }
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
    } else if path == "/" {
        head.title = format!("{name} · {}", crate::brand::TAGLINE);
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
    } else if let Some(page) = PAGE_NAMES.iter().find(|(p, _)| *p == path) {
        head.title = format!("{} · {name}", page.1);
    }
    Ok(head)
}

const PAGE_NAMES: &[(&str, &str)] = &[
    ("/search", "Search"),
    ("/calendar", "Airing"),
    ("/about", "About"),
    ("/privacy", "Privacy"),
    ("/terms", "Terms"),
    ("/whats-new", "What's new"),
    ("/login", "Sign in"),
    ("/signup", "Sign up"),
];

/// At most `max` characters, cut at a word.
fn shorten(text: &str, max: usize) -> String {
    let text = text.trim();
    if text.chars().count() <= max {
        return text.to_string();
    }
    let cut: String = text.chars().take(max).collect();
    let cut = cut.rsplit_once(' ').map_or(cut.as_str(), |(a, _)| a);
    format!("{}…", cut.trim_end_matches([',', '.', ';', ':']))
}

fn escape(text: &str) -> String {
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
        out.push_str("<meta name=\"robots\" content=\"noindex\" />\n");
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
    let title = path
        .strip_prefix("/t/")
        .filter(|id| !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit()));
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

/// The page's waiting mark, as `app.html` writes it.
const WAITING: &str = "<div id=\"splash\" aria-hidden=\"true\">";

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

/// robots.txt: everything open to read with a public address, nothing
/// without one.
pub fn robots(app: Option<&str>) -> String {
    match app {
        Some(app) => format!(
            "User-agent: *\nDisallow: /api/\nDisallow: /img/\nAllow: /\n\nSitemap: {app}/sitemap.xml\n"
        ),
        None => "User-agent: *\nDisallow: /\n".into(),
    }
}

/// The open pages and every listed title anyone has opened here.
pub async fn sitemap(pool: &SqlitePool, app: &str) -> AppResult<String> {
    let titles: Vec<(i64, Option<String>)> = sqlx::query_as(
        "SELECT id, refreshed_at FROM title
          WHERE merged_into IS NULL AND quality_tier = 'listable'
          ORDER BY id LIMIT ?",
    )
    .bind(SITEMAP_TITLES)
    .fetch_all(pool)
    .await?;
    let mut out = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<urlset xmlns=\"http://www.sitemaps.org/schemas/sitemap/0.9\">\n",
    );
    for page in PAGES {
        let path = if *page == "/" { "" } else { page };
        out.push_str(&format!("<url><loc>{}{path}</loc></url>\n", escape(app)));
    }
    for (id, refreshed) in titles {
        out.push_str(&format!("<url><loc>{}/t/{id}</loc>", escape(app)));
        if let Some(day) = refreshed.as_deref().and_then(|d| d.get(..10)) {
            out.push_str(&format!("<lastmod>{day}</lastmod>"));
        }
        out.push_str("</url>\n");
    }
    out.push_str("</urlset>\n");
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
}
