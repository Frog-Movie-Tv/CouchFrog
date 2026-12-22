//! Wikipedia, for one thing: which chapters each volume of a manga holds
//! (`lists`), so a volume is finished when its last chapter is read.
//!
//! Free and keyless (CC BY-SA 4.0, credited on About). Its rules for a
//! caller are kept here: one request at a time, a second apart, under a name
//! of Frog's own, and quiet when it says so. A manga is read once for
//! everyone and kept (`records`); a page never waits for it longer than it
//! chose to, and two people who open one manga share one lookup.

pub mod lists;
pub mod records;

use std::collections::HashSet;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use reqwest::header::{RETRY_AFTER, USER_AGENT};
use reqwest::StatusCode;
use serde_json::Value;

use crate::error::{AppError, AppResult};
use crate::state::AppState;
use crate::timing::Timed;
use lists::{Manga, Page, Span};
use records::Kept;

/// Between two requests.
const SPACING: Duration = Duration::from_secs(1);
/// The most titles one request may name.
const TITLES_MOST: usize = 50;
/// Lists read of one manga: One Piece's stand on seven pages.
const LISTS_MOST: usize = 30;
/// Rounds of following a page to the lists it names.
const ROUNDS: usize = 3;
/// Quiet for this long when Wikipedia says to slow down and not for how long.
const QUIET: Duration = Duration::from_secs(120);

/// How the lookups of one Frog keep out of each other's way.
#[derive(Default)]
pub struct Lookups {
    /// Manga being looked up or waiting for their turn.
    looking: Mutex<HashSet<i64>>,
    /// Held for one whole lookup, with when the last request went out:
    /// different manga queue here in the order they were opened.
    turn: tokio::sync::Mutex<Option<Instant>>,
    /// Wikipedia asked for quiet until then.
    quiet: Mutex<Option<Instant>>,
}

/// A manga's place among the lookups, given back however it ends.
struct Looking {
    state: AppState,
    title_id: i64,
}

impl Looking {
    /// `None` when it is being looked up already.
    fn start(state: &AppState, title_id: i64) -> Option<Looking> {
        let mut looking = state.volume_lists.looking.lock().ok()?;
        looking.insert(title_id).then(|| Looking {
            state: state.clone(),
            title_id,
        })
    }
}

impl Drop for Looking {
    fn drop(&mut self) {
        if let Ok(mut looking) = self.state.volume_lists.looking.lock() {
            looking.remove(&self.title_id);
        }
    }
}

/// What is known of a manga's volumes.
#[derive(Debug, Default, Clone)]
pub struct Volumes {
    /// Wikipedia is still being read: ask again.
    pub pending: bool,
    /// Empty when no list adds up.
    pub spans: Vec<Span>,
}

/// A manga's volumes from what is kept. One never read is looked up now,
/// for at most `wait` before the answer says it is pending; one due again
/// answers as it was and is read behind the answer.
pub async fn volumes_of(state: &AppState, title_id: i64, wait: Duration) -> AppResult<Volumes> {
    let kept = records::kept(&state.pool, title_id).await?;
    let mut pending = false;
    if kept != Kept::Fresh {
        if let Some(looking) = Looking::start(state, title_id) {
            let task = tokio::spawn(async move {
                if let Err(e) = look_up(&looking.state, title_id).await {
                    tracing::info!(title_id, error = %e, "a manga's volumes not read");
                }
            });
            if kept == Kept::Never {
                pending = tokio::time::timeout(wait, task).await.is_err();
            }
        } else {
            pending = kept == Kept::Never;
        }
    }
    Ok(Volumes {
        pending,
        spans: records::spans(&state.pool, title_id, records::OWN).await?,
    })
}

/// Read the next manga in someone's library whose volumes are not known, for
/// the worker. Whether there was one, and an error when Wikipedia is not
/// answering, so the worker leaves it alone a while.
pub async fn read_due(state: &AppState) -> AppResult<bool> {
    let Some(title_id) = records::due(&state.pool, 1).await?.first().copied() else {
        return Ok(false);
    };
    let Some(looking) = Looking::start(state, title_id) else {
        return Ok(true);
    };
    look_up(&looking.state, title_id).await?;
    Ok(true)
}

/// Read one manga's lists and keep what they say.
async fn look_up(state: &AppState, title_id: i64) -> AppResult<()> {
    let mut last = state.volume_lists.turn.lock().await;
    // Another may have read it while this one waited for its turn.
    if records::kept(&state.pool, title_id).await? == Kept::Fresh {
        return Ok(());
    }
    let read = async {
        let (row, detail) = crate::catalog::load_answered(state, title_id).await?;
        let by = crate::volumes::Manga::of(&row.name, &detail);
        // AniList's totals stand once a manga is over.
        let over = row.tmdb_status.as_deref() == Some("Ended");
        let total = |n: Option<i64>| n.filter(|n| over && *n > 0);
        let manga = Manga {
            names: by.names,
            authors: by.authors,
            chapters: total(row.episode_count),
            volumes: total(detail["number_of_seasons"].as_i64()),
        };
        let (manga, pages) = read(state, manga, &mut last).await?;
        Ok::<_, AppError>((lists::decide(&pages, &manga), over))
    }
    .await;
    match read {
        Ok((found, over)) => {
            let again = chrono::Duration::days(match (&found, over) {
                (Ok(_), true) => 90,
                (Ok(_), false) => 7,
                (Err(_), _) => 30,
            });
            let volumes = found.as_ref().map_or(0, Vec::len);
            tracing::info!(title_id, volumes, outcome = ?found.as_ref().err(), "a manga's volumes read");
            records::keep(
                &state.pool,
                title_id,
                found.as_deref().map_err(|e| *e),
                again,
            )
            .await
        }
        Err(e) => {
            records::postpone(&state.pool, title_id, chrono::Duration::hours(1)).await?;
            Err(e)
        }
    }
}

/// The pages that may tell of a manga's volumes: the lists of its name, its
/// own article, and the lists those lead to.
async fn read(
    state: &AppState,
    manga: Manga,
    last: &mut Option<Instant>,
) -> AppResult<(Manga, Vec<Page>)> {
    let mut titles = lists::list_titles(&manga.names);
    titles.extend(lists::article_titles(&manga.names));
    titles.truncate(TITLES_MOST);
    let mut pages = fetch(state, &titles, last).await?;
    let manga = lists::renamed(&manga, &pages);
    let mut asked: HashSet<String> = titles.into_iter().collect();
    for _ in 0..ROUNDS {
        let more: Vec<String> = lists::linked(&pages, &manga)
            .into_iter()
            .filter(|t| asked.insert(t.clone()))
            .take(LISTS_MOST)
            .collect();
        if more.is_empty() {
            break;
        }
        for page in fetch(state, &more, last).await? {
            if !pages.iter().any(|p| p.title == page.title) {
                pages.push(page);
            }
        }
    }
    Ok((manga, pages))
}

/// Pages by their titles, redirects followed, those that exist.
async fn fetch(
    state: &AppState,
    titles: &[String],
    last: &mut Option<Instant>,
) -> AppResult<Vec<Page>> {
    let titles = titles.join("|");
    let mut pages: Vec<Page> = Vec::new();
    let mut go_on: Vec<(String, String)> = Vec::new();
    // A long answer comes in parts, each saying where the next begins.
    for _ in 0..10 {
        let body = ask(state, &titles, &go_on, last).await?;
        for page in body["query"]["pages"].as_array().into_iter().flatten() {
            let text = page["revisions"][0]["slots"]["main"]["content"].as_str();
            if let (Some(title), Some(text)) = (page["title"].as_str(), text) {
                if !pages.iter().any(|p| p.title == title) {
                    pages.push(Page {
                        title: title.to_string(),
                        text: text.to_string(),
                    });
                }
            }
        }
        go_on = body["continue"]
            .as_object()
            .into_iter()
            .flatten()
            .filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_string())))
            .collect();
        if go_on.is_empty() {
            break;
        }
    }
    Ok(pages)
}

/// One request, in its turn.
async fn ask(
    state: &AppState,
    titles: &str,
    go_on: &[(String, String)],
    last: &mut Option<Instant>,
) -> AppResult<Value> {
    let refused = |what: String| AppError::Books(format!("Wikipedia {what}"));
    let quiet = |until: Option<Instant>| -> bool {
        let Ok(mut quiet) = state.volume_lists.quiet.lock() else {
            return false;
        };
        if until.is_some() {
            *quiet = until;
        }
        quiet.is_some_and(|until| until > Instant::now())
    };
    if quiet(None) {
        return Err(refused("asked for quiet".into()));
    }
    if let Some(since) = last.map(|at| at.elapsed()).filter(|s| *s < SPACING) {
        tokio::time::sleep(SPACING - since).await;
    }
    let sent = state
        .http
        .get(&state.config.books.wikipedia_url)
        .query(&[
            ("action", "query"),
            ("prop", "revisions"),
            ("rvprop", "content"),
            ("rvslots", "main"),
            ("redirects", "1"),
            ("format", "json"),
            ("formatversion", "2"),
            ("titles", titles),
        ])
        .query(go_on)
        .header(USER_AGENT, crate::openlibrary::user_agent(state))
        .timeout(Duration::from_secs(20))
        .timed("wikipedia")
        .await;
    *last = Some(Instant::now());
    let res = sent.map_err(|e| refused(format!("did not answer: {}", e.without_url())))?;
    let status = res.status();
    if matches!(
        status,
        StatusCode::TOO_MANY_REQUESTS | StatusCode::SERVICE_UNAVAILABLE
    ) {
        let wait = res
            .headers()
            .get(RETRY_AFTER)
            .and_then(|v| v.to_str().ok()?.trim().parse().ok())
            .map_or(QUIET, Duration::from_secs)
            .clamp(SPACING, Duration::from_secs(3600));
        quiet(Some(Instant::now() + wait));
        return Err(refused(format!("answered {status}")));
    }
    if !status.is_success() {
        return Err(refused(format!("answered {status}")));
    }
    let body: Value = res
        .json()
        .await
        .map_err(|e| refused(format!("was not understood: {}", e.without_url())))?;
    if let Some(code) = body["error"]["code"].as_str() {
        return Err(refused(format!("refused: {code}")));
    }
    Ok(body)
}
