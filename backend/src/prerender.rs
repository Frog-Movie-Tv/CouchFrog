//! What a public page says in its HTML before any script runs.
//!
//! The app is a single page drawn in the browser, so the HTML the server
//! sends held a head and nothing else, and a crawler that does not run
//! scripts saw an empty page with no links. For the pages worth finding (a
//! title, the front page, Airing) the server writes the page's main content
//! as plain HTML (`#prerender`): names, pictures with their alt text, the
//! synopsis, dates, and a real `<a href>` for every title it lists.
//!
//! It is the same content the app then draws, and it never shows: while the
//! scripts load it is clipped out of sight (`#prerender` in `app.html`), the
//! layout removes it as it starts, and only a browser without scripts shows
//! it, in place of the waiting mark (`<noscript>` in `app.html`).

use std::fmt::Write as _;
use std::future::Future;
use std::time::{Duration, Instant};

use chrono::Utc;
use sqlx::SqlitePool;

use crate::airing;
use crate::catalog;
use crate::error::AppResult;
use crate::seo::escape;
use crate::state::AppState;
use crate::tmdb::models::SearchItem;

/// Titles a list shows here: the first screen's worth and a little more.
const LIST: usize = 24;

/// How long a visitor's front page and Airing are kept. Both read the same
/// for every visitor and take some 180 queries to write, ten times a plain
/// page: on 2026-12-26 the live server, short of memory, took 16 s for each
/// `/calendar` a crawler asked for, and every other page waited behind it.
const KEEP: Duration = Duration::from_secs(300);

/// One kept page and when it was written.
type Page = tokio::sync::Mutex<Option<(Instant, String)>>;

/// The pages kept (`AppState.pages`, not a static: the tests run many
/// databases in one process).
#[derive(Default)]
pub struct Kept {
    front: Page,
    calendar: Page,
}

/// The page written less than `KEEP` ago, else `write`'s. The lock is held
/// while it is written, so visitors arriving together wait for one writing
/// instead of each starting their own.
async fn kept(page: &Page, write: impl Future<Output = AppResult<String>>) -> AppResult<String> {
    let mut page = page.lock().await;
    if let Some((at, html)) = page.as_ref() {
        if at.elapsed() < KEEP {
            return Ok(html.clone());
        }
    }
    let html = write.await?;
    // A page with no list (a provider down, Airing not built yet) is not
    // kept, so the next visitor has it written again.
    if html.contains("<section>") {
        *page = Some((Instant::now(), html.clone()));
    }
    Ok(html)
}

/// The page's content as HTML, for the paths that have one.
pub async fn body_for(state: &AppState, path: &str, signed_in: bool) -> AppResult<Option<String>> {
    let inner = if let Some(id) = path
        .strip_prefix("/t/")
        .filter(|id| !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit()))
        .and_then(|id| id.parse::<i64>().ok())
    {
        title(&state.pool, id).await?
    } else if let Some(id) = numbered(path, "/person/") {
        credited(&state.pool, id, false).await?
    } else if let Some(id) = numbered(path, "/studio/") {
        credited(&state.pool, id, true).await?
    } else if path == "/" && !signed_in {
        Some(kept(&state.pages.front, front(state)).await?)
    } else if path == "/calendar" && !signed_in {
        Some(kept(&state.pages.calendar, calendar(&state.pool)).await?)
    } else {
        None
    };
    Ok(inner.map(|html| format!("<main id=\"prerender\">{html}</main>\n")))
}

/// The number in `/person/{id}` or `/studio/{id}`, and nothing after it.
fn numbered(path: &str, page: &str) -> Option<i64> {
    path.strip_prefix(page)?.parse().ok()
}

/// The most titles of one person or studio written here.
const CREDITS: i64 = 60;

/// (role, title, name, release day, poster)
type CreditRow = (String, i64, String, Option<String>, Option<String>);

/// A person's or a studio's page: who they are and the titles Frog lists of
/// theirs, newest first. Nothing for someone with none, whose page says
/// noindex as well (`seo::credited`).
async fn credited(pool: &SqlitePool, id: i64, studio: bool) -> AppResult<Option<String>> {
    // Shared: credits belong to titles, not to anyone's account.
    let who: Option<(String, Option<String>)> = sqlx::query_as(
        "SELECT name, profile_path FROM title_person
          WHERE tmdb_id = ? AND role IN (SELECT value FROM json_each(?))
          ORDER BY profile_path IS NULL LIMIT 1",
    )
    .bind(id)
    .bind(crate::seo::roles(studio))
    .fetch_optional(pool)
    .await?;
    let Some((who, face)) = who.filter(|(w, _)| !w.trim().is_empty()) else {
        return Ok(None);
    };
    let rows: Vec<CreditRow> = sqlx::query_as(
        "SELECT p.role, t.id, t.name, t.release_date, t.poster_path
           FROM title_person p JOIN title t ON t.id = p.title_id
          WHERE p.tmdb_id = ? AND p.role IN (SELECT value FROM json_each(?))
            AND t.merged_into IS NULL AND t.quality_tier = 'listable'
          GROUP BY p.role, t.id
          ORDER BY t.release_date DESC, t.id LIMIT ?",
    )
    .bind(id)
    .bind(crate::seo::roles(studio))
    .bind(CREDITS)
    .fetch_all(pool)
    .await?;
    if rows.is_empty() {
        return Ok(None);
    }
    let mut h = format!("<article><h1>{}</h1>", escape(&who));
    if let Some(src) = face.as_deref().and_then(picture) {
        let _ = write!(
            h,
            "<img src=\"{}\" alt=\"{}\" loading=\"lazy\" />",
            escape(&src),
            escape(&who)
        );
    }
    for (role, heading) in [
        ("director", "Directed"),
        ("creator", "Created"),
        ("cast", "Appears in"),
        ("studio", "Films and shows"),
    ] {
        let cards: Vec<Card> = rows
            .iter()
            .filter(|r| r.0 == role)
            .map(|(_, id, name, day, poster)| Card {
                href: format!("/t/{id}"),
                name: name.clone(),
                year: day.as_deref().and_then(|d| d.get(..4)).map(str::to_string),
                poster: poster.clone(),
                line: None,
            })
            .collect();
        h.push_str(&section(heading, &cards));
    }
    h.push_str("</article>");
    Ok(Some(h))
}

/// A title's page: everything its first screen says, and where it leads.
async fn title(pool: &SqlitePool, id: i64) -> AppResult<Option<String>> {
    let Ok(t) = catalog::get_title(pool, id).await else {
        return Ok(None);
    };
    let mut h = String::new();
    let year = t.release_date.as_deref().and_then(|d| d.get(..4));
    let kind = kind_word(if t.light_novel {
        "light novel"
    } else {
        &t.kind
    });
    let _ = write!(h, "<article><h1>{}</h1>", escape(&t.name));
    let mut facts = vec![kind.to_string()];
    if let Some(y) = year {
        facts.push(y.to_string());
    }
    if let Some(status) = t.tmdb_status.as_deref().filter(|s| !s.is_empty()) {
        facts.push(status.to_string());
    }
    if let Some(minutes) = t.runtime.filter(|m| *m > 0 && t.kind == "movie") {
        facts.push(format!("{}h {}m", minutes / 60, minutes % 60));
    }
    let _ = write!(h, "<p>{}</p>", escape(&facts.join(" · ")));
    if let Some(p) = t.poster_path.as_deref().filter(|p| p.starts_with('/')) {
        let poster = format!(
            "<img src=\"/img/w342{}\" alt=\"{} poster\" width=\"342\" height=\"513\" />",
            escape(p),
            escape(&t.name)
        );
        // A title with a backdrop draws no poster in its hero, so a browser
        // with scripts would fetch this one for nothing, beside the pictures
        // the first screen waits on. Without scripts it is shown as before.
        if t.backdrop_path.as_deref().is_some_and(|b| !b.is_empty()) {
            let _ = write!(h, "<noscript>{poster}</noscript>");
        } else {
            h.push_str(&poster);
        }
    }
    if let Some(text) = t
        .overview
        .as_deref()
        .map(crate::seo::plain)
        .filter(|o| !o.is_empty())
    {
        let _ = write!(h, "<p>{}</p>", escape(&text));
    }
    let genres = catalog::parse_genres(&t.genres_json);
    if !genres.is_empty() {
        let _ = write!(h, "<p>Genres: {}</p>", escape(&genres.join(", ")));
    }

    let mut dl = Vec::new();
    if let Some(d) = t.release_date.as_deref().filter(|d| !d.is_empty()) {
        let label = match t.kind.as_str() {
            "movie" => "Released",
            "tv" => "First aired",
            _ => "Published",
        };
        dl.push((label, d.to_string()));
    }
    if t.kind == "tv" {
        if let Some(d) = t.last_air_date.as_deref().filter(|d| !d.is_empty()) {
            dl.push(("Last aired", d.to_string()));
        }
        if let Some(n) = t.season_count.filter(|n| *n > 0) {
            dl.push(("Seasons", n.to_string()));
        }
    }
    if let Some(n) = t.episode_count.filter(|n| *n > 0) {
        let label = if matches!(t.kind.as_str(), "manga" | "book" | "comic") {
            "Chapters"
        } else {
            "Episodes"
        };
        dl.push((label, n.to_string()));
    }
    if let Some(n) = t.pages.filter(|n| *n > 0) {
        dl.push(("Pages", n.to_string()));
    }
    if let Some(next) = catalog::coming(pool, id).await? {
        let mut line = format!("S{}E{} on {}", next.season, next.episode, next.air_date);
        if let Some(name) = next.name.filter(|n| !n.is_empty()) {
            line = format!("{line}: {name}");
        }
        dl.push(("Next episode", line));
    }
    if !dl.is_empty() {
        h.push_str("<dl>");
        for (k, v) in dl {
            let _ = write!(h, "<dt>{k}</dt><dd>{}</dd>", escape(&v));
        }
        h.push_str("</dl>");
    }

    if t.kind == "tv" {
        h.push_str(&seasons(pool, id).await?);
    }
    h.push_str(&credits(pool, id).await?);
    h.push_str(&related(pool, &t).await?);
    h.push_str("</article>");
    Ok(Some(h))
}

/// Each season with its episodes' count and when it aired.
async fn seasons(pool: &SqlitePool, id: i64) -> AppResult<String> {
    // Shared: episodes belong to the title.
    let rows: Vec<(i64, i64, Option<String>, Option<String>)> = sqlx::query_as(
        "SELECT season_number, COUNT(*), MIN(air_date), MAX(air_date) FROM episode
          WHERE title_id = ? AND season_number > 0
          GROUP BY season_number ORDER BY season_number",
    )
    .bind(id)
    .fetch_all(pool)
    .await?;
    if rows.is_empty() {
        return Ok(String::new());
    }
    let mut h = String::from("<section><h2>Seasons</h2><ul>");
    for (season, count, first, last) in rows {
        let _ = write!(h, "<li>Season {season}: {count} episodes");
        match (first.as_deref(), last.as_deref()) {
            (Some(a), Some(b)) if a != b => {
                let _ = write!(h, ", {} to {}", escape(a), escape(b));
            }
            (Some(a), _) => {
                let _ = write!(h, ", {}", escape(a));
            }
            _ => {}
        }
        h.push_str("</li>");
    }
    h.push_str("</ul></section>");
    Ok(h)
}

/// The cast and the makers Frog keeps, each a link to their page.
async fn credits(pool: &SqlitePool, id: i64) -> AppResult<String> {
    // Shared: credits belong to the title.
    let rows: Vec<(String, i64, String)> = sqlx::query_as(
        "SELECT role, tmdb_id, name FROM title_person
          WHERE title_id = ? AND tmdb_id > 0 AND ord < 12
          ORDER BY CASE role WHEN 'director' THEN 0 WHEN 'creator' THEN 1
                   WHEN 'cast' THEN 2 ELSE 3 END, ord",
    )
    .bind(id)
    .fetch_all(pool)
    .await?;
    if rows.is_empty() {
        return Ok(String::new());
    }
    let mut h = String::from("<section><h2>Cast and crew</h2><ul>");
    for (role, person, name) in rows {
        let (page, what) = match role.as_str() {
            "studio" => ("studio", "Studio"),
            "director" => ("person", "Director"),
            "creator" => ("person", "Creator"),
            _ => ("person", "Cast"),
        };
        let _ = write!(
            h,
            "<li><a href=\"/{page}/{person}\">{}</a> ({what})</li>",
            escape(&name)
        );
    }
    h.push_str("</ul></section>");
    Ok(h)
}

/// The rest of its collection that Frog keeps and lists.
async fn related(pool: &SqlitePool, t: &catalog::TitleRow) -> AppResult<String> {
    let Some(collection) = t.collection_id else {
        return Ok(String::new());
    };
    // Shared: titles are nobody's.
    let rows: Vec<(i64, String, Option<String>, Option<String>)> = sqlx::query_as(
        "SELECT id, name, release_date, poster_path FROM title
          WHERE collection_id = ? AND id <> ? AND merged_into IS NULL
            AND quality_tier = 'listable'
          ORDER BY release_date LIMIT 12",
    )
    .bind(collection)
    .bind(t.id)
    .fetch_all(pool)
    .await?;
    if rows.is_empty() {
        return Ok(String::new());
    }
    let cards: Vec<Card> = rows
        .into_iter()
        .map(|(id, name, date, poster)| Card {
            href: format!("/t/{id}"),
            name,
            year: date.as_deref().and_then(|d| d.get(..4)).map(str::to_string),
            poster,
            line: None,
        })
        .collect();
    Ok(section("Related", &cards))
}

/// A visitor's front page: the rows Landing draws.
async fn front(state: &AppState) -> AppResult<String> {
    let rows = crate::routes::front::build(state, crate::auth::NOBODY).await?;
    // The page's one heading is under the waiting mark (`seo::front_heading`).
    let mut h = format!("<p>{}</p>", escape(crate::brand::DESCRIPTION));
    for (_, name, items) in rows {
        let cards: Vec<Card> = items
            .iter()
            .take(LIST)
            .filter_map(Card::from_item)
            .collect();
        h.push_str(&section(name, &cards));
    }
    h.push_str(
        "<p><a href=\"/calendar\">Airing this week</a> · <a href=\"/search\">Search</a> · \
         <a href=\"/about\">About</a> · <a href=\"/signup\">Sign up free</a></p>",
    );
    Ok(h)
}

/// Airing: today and the next six days, the most popular first.
async fn calendar(pool: &SqlitePool) -> AppResult<String> {
    let zone = crate::announce::time_zone(pool, crate::auth::NOBODY).await;
    let today = Utc::now().with_timezone(&zone).date_naive();
    let (_, last) = airing::window(today);
    let mut h = String::from("<h1>Airing this week</h1>");
    let mut day = today;
    let mut shown = 0;
    while day <= last && shown < 7 {
        let listed = airing::day(
            pool,
            crate::auth::NOBODY,
            zone,
            day,
            &airing::Filters::default(),
            0,
            LIST as i64,
        )
        .await?;
        let cards: Vec<Card> = listed
            .items
            .into_iter()
            .map(|i| {
                let line = if i.kind == "movie" {
                    "Film".to_string()
                } else {
                    let mut l = format!("S{}E{}", i.season, i.episode);
                    if let Some(n) = i.episode_name.filter(|n| !n.is_empty()) {
                        l = format!("{l} · {n}");
                    }
                    if let Some(net) = i.network.filter(|n| !n.is_empty()) {
                        l = format!("{l} · {net}");
                    }
                    l
                };
                Card {
                    href: match i.id {
                        Some(id) => format!("/t/{id}"),
                        None => format!("/title/{}/{}", i.kind, i.tmdb_id),
                    },
                    name: i.name,
                    year: None,
                    poster: i.poster_path,
                    line: Some(line),
                }
            })
            .collect();
        h.push_str(&section(&day.format("%A %-d %B").to_string(), &cards));
        day += chrono::Duration::days(1);
        shown += 1;
    }
    Ok(h)
}

/// One title in a list: a link with its poster and name.
struct Card {
    href: String,
    name: String,
    year: Option<String>,
    poster: Option<String>,
    line: Option<String>,
}

impl Card {
    fn from_item(i: &SearchItem) -> Option<Card> {
        let href = if let Some(id) = i.id {
            format!("/t/{id}")
        } else if let Some(t) = i.tmdb_id {
            format!(
                "/title/{}/{t}",
                if i.kind == "movie" { "movie" } else { "tv" }
            )
        } else if let Some(a) = i.anilist_id {
            format!("/title/anilist/{a}")
        } else if let Some(h) = i.hardcover_id {
            format!("/title/hardcover/{h}")
        } else if let Some(s) = i.hardcover_series_id {
            format!("/title/hardcover-series/{s}")
        } else if let Some(m) = i.metron_id {
            format!("/title/metron/{m}")
        } else {
            format!("/title/openlibrary/{}", i.openlibrary_id?)
        };
        Some(Card {
            href,
            name: i.name.clone(),
            year: i.year.map(|y| y.to_string()),
            poster: i.poster_path.clone(),
            line: None,
        })
    }
}

fn section(name: &str, cards: &[Card]) -> String {
    if cards.is_empty() {
        return String::new();
    }
    let mut h = format!("<section><h2>{}</h2><ul>", escape(name));
    for c in cards {
        // A title Frog does not keep yet has no page to index at its
        // provider's address: a crawler has nothing to go there for.
        let rel = if c.href.starts_with("/title/") {
            " rel=\"nofollow\""
        } else {
            ""
        };
        let _ = write!(h, "<li><a href=\"{}\"{rel}>", escape(&c.href));
        if let Some(src) = c.poster.as_deref().and_then(picture) {
            let _ = write!(
                h,
                "<img src=\"{}\" alt=\"{} poster\" width=\"185\" height=\"278\" loading=\"lazy\" />",
                escape(&src),
                escape(&c.name)
            );
        }
        let _ = write!(h, "{}", escape(&c.name));
        if let Some(y) = &c.year {
            let _ = write!(h, " ({})", escape(y));
        }
        h.push_str("</a>");
        if let Some(line) = &c.line {
            let _ = write!(h, " {}", escape(line));
        }
        h.push_str("</li>");
    }
    h.push_str("</ul></section>");
    h
}

/// A poster's address as the app asks for it: TMDB's paths through the
/// picture proxy, a full address as it is.
fn picture(path: &str) -> Option<String> {
    if path.starts_with('/') {
        Some(format!("/img/w185{path}"))
    } else if path.starts_with("https://") {
        Some(path.to_string())
    } else {
        None
    }
}

fn kind_word(kind: &str) -> &'static str {
    match kind {
        "movie" => "Film",
        "tv" => "Show",
        "manga" => "Manga",
        "light novel" => "Light novel",
        "book" => "Book",
        "comic" => "Comic",
        _ => "Title",
    }
}

/// `html` with `block` written in just before the app's own container, or
/// before `</body>` when it has none.
pub fn inject(html: &str, block: &str) -> String {
    let at = html
        .find("<div style=\"display: contents\">")
        .or_else(|| html.find("</body>"));
    match at {
        Some(at) => format!("{}{}{}", &html[..at], block, &html[at..]),
        None => html.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_list_is_links_with_named_pictures() {
        let cards = [Card {
            href: "/t/7".into(),
            name: "Pond & Lily".into(),
            year: Some("2001".into()),
            poster: Some("/abc.jpg".into()),
            line: Some("S1E2".into()),
        }];
        let h = section("Trending", &cards);
        assert!(h.contains("<a href=\"/t/7\">"), "{h}");
        assert!(
            h.contains("src=\"/img/w185/abc.jpg\" alt=\"Pond &amp; Lily poster\""),
            "{h}"
        );
        assert!(h.contains("Pond &amp; Lily (2001)</a> S1E2"), "{h}");
        assert_eq!(section("Empty", &[]), "");
    }

    #[tokio::test]
    async fn a_page_is_written_once_while_kept() {
        let page = Page::default();
        let list = || async { Ok("<section>one</section>".to_string()) };
        assert_eq!(kept(&page, list()).await.unwrap(), "<section>one</section>");
        let again = kept(&page, async { panic!("written a second time") }).await;
        assert_eq!(again.unwrap(), "<section>one</section>");

        // A page with no list is written again for the next visitor.
        let empty = Page::default();
        assert_eq!(
            kept(&empty, async { Ok("<h1>a</h1>".into()) })
                .await
                .unwrap(),
            "<h1>a</h1>"
        );
        assert_eq!(
            kept(&empty, list()).await.unwrap(),
            "<section>one</section>"
        );
    }

    #[test]
    fn the_block_goes_before_the_app() {
        let page =
            "<body><div id=\"splash\"></div><div style=\"display: contents\">app</div></body>";
        let out = inject(page, "<main id=\"prerender\">x</main>");
        assert!(
            out.contains("</div><main id=\"prerender\">x</main><div style=\"display: contents\">")
        );
        assert_eq!(inject("<p>", "x"), "<p>");
    }
}
