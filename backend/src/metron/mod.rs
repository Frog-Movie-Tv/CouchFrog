//! Metron: comics.
//!
//! Metron (metron.cloud) is a free, community-edited comics database with a
//! REST API. Frog reads it with a personal key (`METRON_API_KEY`, a Bearer
//! token from a Metron account); without one there are no comics.
//!
//! A comic in Frog is a **series** (kind `comic`, provider `metron`, its
//! series id): "Ultimate Spider-Man (2000)" is one title holding issues #1
//! to #133, read like a manga's chapters (`progress`, `chapter_read`). An
//! issue is never a title of its own, so a search lists every series once.
//! Collected editions (trade paperbacks, hardcovers, omnibuses) reprint
//! the issues and are left out of search (`shape::listable`).
//!
//! A series' universe ("Ultimate Universe", Earth-1610) is read from its
//! first issue, and the universe's series make its reading order, oldest
//! first (`shape::universe_order`). Metron's own reading lists are not used:
//! they are its members' lists, and few universes have one.
//!
//! Metron allows 20 requests a minute and 5,000 a day for an account. Frog
//! counts its own (`Pace`) and stops short of both; a search goes first,
//! everything else waits its turn. Its list of series is read ahead and a
//! search answers from that (`index`); until it is read through, Metron is
//! asked. Answers are kept: a search a day, a series, its issues and a
//! universe a week.
//!
//! Its data is shared under CC BY-SA 4.0; About says so.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use chrono::Utc;
use reqwest::header::{RETRY_AFTER, USER_AGENT};
use serde_json::{json, Value};

use crate::clock::Stamp;
use crate::error::{AppError, AppResult};
use crate::state::AppState;
use crate::timing::Timed;
use crate::tmdb::models::SearchItem;

pub mod collected;
pub mod index;
pub mod shape;

/// Calls a minute Frog makes at most (Metron allows 20), and what anything
/// nobody waits on may use of them, so a search always finds room.
const PER_MINUTE: usize = 18;
const UNHURRIED_PER_MINUTE: usize = 12;

/// Calls a day Frog makes at most (Metron allows 5,000). Past it only
/// what is kept answers until the day turns.
const PER_DAY: u32 = 4_500;

/// Of those, what reading ahead leaves for pages people open: the index
/// asks about one series after another, and alone could spend the day.
const DAY_FOR_PEOPLE: u32 = 1_000;

/// The longest a "slow down" is waited out before the call counts as failed.
const LONGEST_WAIT: Duration = Duration::from_secs(4);

/// How long a search waits for Metron before answering "still loading".
const SEARCH_WAIT: Duration = Duration::from_millis(2500);

/// A page of Metron's lists holds a hundred; this many pages are read of a
/// series' issues: 1,200, which holds *Detective Comics*.
const MOST_PAGES: usize = 12;

/// Pages of a universe's series read: past `shape::UNIVERSE_MOST` series a
/// universe is no reading order, so two pages say all there is to say.
const UNIVERSE_PAGES: usize = 2;

/// Pages of series a search reads: two hundred series. Metron lists them
/// by name, so a word many share ("batman") lists more than this.
const SEARCH_PAGES: usize = 2;

/// First issues asked one by one for a search's best answers without a
/// cover.
const COVERS_ASKED: usize = 4;

fn fail(detail: impl Into<String>) -> AppError {
    AppError::Books(detail.into())
}

/// Whether this Frog reads comics at all.
pub fn enabled(state: &AppState) -> bool {
    state.config.metron.is_some()
}

struct Pace {
    sent: VecDeque<Instant>,
    day: Option<chrono::NaiveDate>,
    today: u32,
}

static GATE: tokio::sync::Mutex<Pace> = tokio::sync::Mutex::const_new(Pace {
    sent: VecDeque::new(),
    day: None,
    today: 0,
});

impl Pace {
    /// How long a call must wait at `now`; zero means it goes, and is
    /// counted. `Err` when the day's calls are spent.
    fn wait(&mut self, now: Instant, hurried: bool) -> Result<Duration, ()> {
        let day = Utc::now().date_naive();
        if self.day != Some(day) {
            self.day = Some(day);
            self.today = 0;
        }
        // Reading ahead stops short of the day's calls, so a page someone
        // opens still has some, as `hardcover::pace` keeps for searches.
        let most = if hurried {
            PER_DAY
        } else {
            PER_DAY - DAY_FOR_PEOPLE
        };
        if self.today >= most {
            return Err(());
        }
        while self
            .sent
            .front()
            .is_some_and(|at| now.duration_since(*at) >= Duration::from_secs(60))
        {
            self.sent.pop_front();
        }
        let room = if hurried {
            PER_MINUTE
        } else {
            UNHURRIED_PER_MINUTE
        };
        if self.sent.len() >= room {
            let frees = self.sent[self.sent.len() - room] + Duration::from_secs(60);
            return Ok(frees
                .saturating_duration_since(now)
                .max(Duration::from_millis(1)));
        }
        self.sent.push_back(now);
        self.today += 1;
        Ok(Duration::ZERO)
    }
}

/// Waits for a turn. A hurried call that would wait longer than a search can
/// fails instead; a day spent fails at once.
async fn turn(hurried: bool) -> AppResult<()> {
    let started = Instant::now();
    loop {
        let wait = {
            let mut pace = GATE.lock().await;
            pace.wait(Instant::now(), hurried)
                .map_err(|()| fail("Metron's calls for today are spent"))?
        };
        if wait.is_zero() {
            return Ok(());
        }
        if hurried && started.elapsed() + wait > SEARCH_WAIT {
            return Err(fail("Metron is busy"));
        }
        tokio::time::sleep(wait).await;
    }
}

/// One GET of Metron's API (`path` after `/api/`, with its query), tried
/// again once after a "slow down" or a server error.
async fn call(
    state: &AppState,
    path: &str,
    query: &[(&str, String)],
    hurried: bool,
) -> AppResult<Value> {
    let Some(key) = state.config.metron.as_ref() else {
        return Err(fail("Metron has no key here"));
    };
    let url = format!("{}/{}", key.api_url.trim_end_matches('/'), path);
    let mut last = String::from("no answer");
    for attempt in 0..2 {
        turn(hurried).await?;
        let res = match state
            .http
            .get(&url)
            .query(query)
            .bearer_auth(&key.token)
            .header(USER_AGENT, crate::openlibrary::user_agent(state))
            // Someone is waiting on a hurried call: it gives up sooner and
            // is not sent twice, or a page hung half a minute with Metron down.
            .timeout(Duration::from_secs(if hurried { 6 } else { 15 }))
            .timed("metron")
            .await
        {
            Ok(res) => res,
            Err(e) => {
                last = e.without_url().to_string();
                if hurried {
                    break;
                }
                continue;
            }
        };
        let status = res.status();
        if status == reqwest::StatusCode::UNAUTHORIZED || status == reqwest::StatusCode::FORBIDDEN {
            tracing::warn!(%status, "Metron refused the key; set a new METRON_API_KEY");
            return Err(fail(format!("Metron refused the key ({status})")));
        }
        if status == reqwest::StatusCode::NOT_FOUND {
            return Err(AppError::NotFound("Metron has no such comic".into()));
        }
        if status == reqwest::StatusCode::TOO_MANY_REQUESTS || status.is_server_error() {
            last = status.to_string();
            let wait = res
                .headers()
                .get(RETRY_AFTER)
                .and_then(|v| v.to_str().ok())
                .and_then(|v| v.trim().parse::<u64>().ok())
                .map_or(Duration::from_secs(2), Duration::from_secs);
            if attempt == 0 && wait <= LONGEST_WAIT {
                tokio::time::sleep(wait).await;
                continue;
            }
            break;
        }
        if !status.is_success() {
            return Err(fail(format!("Metron answered {status}")));
        }
        return res
            .json()
            .await
            .map_err(|e| fail(format!("Metron: {}", e.without_url())));
    }
    Err(fail(format!("Metron: {last}")))
}

/// What the shared cache keeps under `key`, while it lasts.
async fn kept(state: &AppState, key: &str) -> AppResult<Option<Value>> {
    let kept: Option<(Vec<u8>,)> =
        sqlx::query_as("SELECT body FROM tmdb_cache WHERE cache_key = ? AND expires_at > ?")
            .bind(format!("metron:{key}"))
            .bind(Utc::now().stamp())
            .fetch_optional(&state.pool)
            .await?;
    Ok(kept.and_then(|(b,)| crate::tmdb::unpack(&b)))
}

async fn keep(state: &AppState, key: &str, body: &Value, days: i64) -> AppResult<()> {
    let now = Utc::now();
    sqlx::query(
        "INSERT INTO tmdb_cache (cache_key, body, fetched_at, expires_at) VALUES (?, ?, ?, ?)
         ON CONFLICT (cache_key) DO UPDATE SET
            body = excluded.body, fetched_at = excluded.fetched_at,
            expires_at = excluded.expires_at",
    )
    .bind(format!("metron:{key}"))
    .bind(crate::tmdb::pack(body))
    .bind(now.stamp())
    .bind((now + chrono::Duration::days(days)).stamp())
    .execute(&state.pool)
    .await?;
    Ok(())
}

/// A list Metron pages, read whole up to `MOST_PAGES`, as one array.
async fn all_pages(
    state: &AppState,
    path: &str,
    query: &[(&str, String)],
    hurried: bool,
) -> AppResult<Vec<Value>> {
    pages(state, path, query, hurried, MOST_PAGES).await
}

/// The first `most` pages of a list someone is waiting on.
async fn all_pages_upto(
    state: &AppState,
    path: &str,
    query: &[(&str, String)],
    most: usize,
) -> AppResult<Vec<Value>> {
    pages(state, path, query, true, most).await
}

async fn pages(
    state: &AppState,
    path: &str,
    query: &[(&str, String)],
    hurried: bool,
    most: usize,
) -> AppResult<Vec<Value>> {
    let mut out = Vec::new();
    for page in 1..=most {
        let mut asked = query.to_vec();
        asked.push(("page", page.to_string()));
        let data = call(state, path, &asked, hurried).await?;
        out.extend(data["results"].as_array().cloned().unwrap_or_default());
        if data["next"].is_null() {
            break;
        }
    }
    Ok(out)
}

/// A name as it is asked and kept: its words, single spaces, lower case.
///
/// A leading "the" is left off when what follows is long enough to stand on
/// its own: Metron matches the name as written, and files Neil Gaiman's
/// series as "Sandman", so "the sandman" missed it. Without the article
/// Metron still finds every "The Sandman …" too. "The Boys" keeps it, since
/// "boys" alone is in hundreds of names.
fn asked(term: &str) -> String {
    let plain = term
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase();
    match plain.strip_prefix("the ") {
        Some(rest) if rest.chars().filter(|c| c.is_alphanumeric()).count() >= 6 => rest.to_string(),
        _ => plain,
    }
}

/// Metron's answer to a search: the series with the words in their name,
/// and the first issue of each (for its cover), in one record. Kept a day.
/// With `kept_only` never asked; `None` when Metron has not answered yet.
pub async fn search(state: &AppState, term: &str, kept_only: bool) -> AppResult<Option<Value>> {
    let term = asked(term);
    if term.chars().count() < 2 {
        return Ok(Some(json!({ "series": [], "firsts": [] })));
    }
    let key = format!("search:2:{term}");
    if let Some(data) = index::search(&state.pool, &term).await? {
        return Ok(Some(data));
    }
    if let Some(data) = kept(state, &key).await? {
        return Ok(Some(data));
    }
    if kept_only {
        return Ok(None);
    }
    // Each series' first issue, for its cover: one call for the first
    // hundred, since Metron's series list carries no picture.
    let (named, first) = (
        [("name", term.clone())],
        [("series_name", term.clone()), ("number", "1".into())],
    );
    let (series, firsts) = tokio::join!(
        all_pages_upto(state, "series/", &named, SEARCH_PAGES),
        call(state, "issue/", &first, true)
    );
    let series = series?;
    let mut firsts: Vec<Value> = firsts
        .map(|d| d["results"].as_array().cloned().unwrap_or_default())
        .unwrap_or_default();
    let mut data = json!({ "series": series, "firsts": firsts });
    // A name many series share ("batman") has more first issues than one
    // page holds: the best answers still without one are asked apiece.
    let asked = shape::without_cover(&data, &term, COVERS_ASKED)
        .into_iter()
        .map(
            |id| async move { call(state, "issue/", &[("series_id", id.to_string())], true).await },
        );
    for found in futures_util::future::join_all(asked)
        .await
        .into_iter()
        .flatten()
    {
        let rows = found["results"].as_array().cloned().unwrap_or_default();
        firsts.extend(shape::opening(&rows).cloned());
    }
    data["firsts"] = json!(firsts);
    keep(state, &key, &data, 1).await?;
    Ok(Some(data))
}

/// A series' detail, kept a week.
pub async fn series(state: &AppState, id: i64) -> AppResult<Value> {
    let key = format!("series:1:{id}");
    if let Some(data) = kept(state, &key).await? {
        return Ok(data);
    }
    let data = call(state, &format!("series/{id}/"), &[], true).await?;
    keep(state, &key, &data, 7).await?;
    Ok(data)
}

/// A series' issues in Metron's order (cover date, then number), kept a
/// week. `None` with `kept_only` when none are kept.
pub async fn issues(state: &AppState, id: i64, kept_only: bool) -> AppResult<Option<Vec<Value>>> {
    let key = format!("issues:1:{id}");
    if let Some(data) = kept(state, &key).await? {
        return Ok(data.as_array().cloned());
    }
    if kept_only {
        return Ok(None);
    }
    let list = all_pages(state, &format!("series/{id}/issue_list/"), &[], false).await?;
    keep(state, &key, &json!(list), 7).await?;
    Ok(Some(list))
}

/// The issues of a comic that is one series or several carried on
/// (`index::run`), in order; `None` with `kept_only` when one is missing.
async fn run_issues(
    state: &AppState,
    run: &[i64],
    kept_only: bool,
) -> AppResult<Option<Vec<Value>>> {
    let mut out = Vec::new();
    for id in run {
        let Some(list) = issues(state, *id, kept_only).await? else {
            return Ok(None);
        };
        out.extend(list);
    }
    Ok(Some(out))
}

/// One issue's detail (its makers, universes and story arcs), kept a month.
pub async fn issue(state: &AppState, id: i64) -> AppResult<Value> {
    let key = format!("issue:1:{id}");
    if let Some(data) = kept(state, &key).await? {
        return Ok(data);
    }
    let data = call(state, &format!("issue/{id}/"), &[], false).await?;
    keep(state, &key, &data, 30).await?;
    Ok(data)
}

/// One issue's detail for a page someone waits on, kept as `issue` keeps it.
async fn issue_now(state: &AppState, id: i64) -> AppResult<Value> {
    let key = format!("issue:1:{id}");
    if let Some(data) = kept(state, &key).await? {
        return Ok(data);
    }
    let data = call(state, &format!("issue/{id}/"), &[], true).await?;
    keep(state, &key, &data, 30).await?;
    Ok(data)
}

/// A universe's detail and every series with an issue in it (up to
/// `MOST_PAGES` hundred), kept a week.
pub async fn universe(state: &AppState, id: i64) -> AppResult<Value> {
    let key = format!("universe:1:{id}");
    if let Some(data) = kept(state, &key).await? {
        return Ok(data);
    }
    let detail = call(state, &format!("universe/{id}/"), &[], false).await?;
    let series = pages(
        state,
        "series/",
        &[("universe_id", id.to_string())],
        false,
        UNIVERSE_PAGES,
    )
    .await?;
    let data = json!({ "universe": detail, "series": series });
    keep(state, &key, &data, 7).await?;
    Ok(data)
}

/// A series' first hundred issues, kept a week: enough for its cover,
/// its first issue and when it began, in one call someone waits on.
async fn first_issues(state: &AppState, id: i64) -> AppResult<Vec<Value>> {
    if let Some(list) = issues(state, id, true).await? {
        return Ok(list);
    }
    let key = format!("issues-first:1:{id}");
    if let Some(data) = kept(state, &key).await? {
        return Ok(data.as_array().cloned().unwrap_or_default());
    }
    let data = call(state, &format!("series/{id}/issue_list/"), &[], true).await?;
    let list = data["results"].as_array().cloned().unwrap_or_default();
    // Most series fit on one page, and then this is the whole list: asked
    // for again behind the page it waited its turn, forty seconds once.
    let key = if data["next"].is_null() {
        format!("issues:1:{id}")
    } else {
        key
    };
    keep(state, &key, &json!(list), 7).await?;
    Ok(list)
}

/// A comic series in TMDB's shape for `catalog`, from its detail, its
/// first issues and its first issue's detail (makers): three calls at most,
/// since a page waits on them. Its whole list of issues is read behind the
/// page (`page_issues`).
pub async fn detail(state: &AppState, id: i64) -> AppResult<Value> {
    let run = index::run(&state.pool, id).await?;
    let id = run[0];
    let (series_detail, issues) = tokio::join!(series(state, id), first_issues(state, id));
    let (mut series_detail, mut issues) = (series_detail?, issues.unwrap_or_default());
    // A comic another publisher carried on ends where the last one did.
    for part in &run[1..] {
        let (more, listed) = tokio::join!(series(state, *part), first_issues(state, *part));
        let more = more?;
        let count = |s: &Value| s["issue_count"].as_i64().unwrap_or(0);
        series_detail["issue_count"] = json!(count(&series_detail) + count(&more));
        series_detail["year_end"] = more["year_end"].clone();
        series_detail["status"] = more["status"].clone();
        issues.extend(listed.unwrap_or_default());
    }
    let first = match issues.first().and_then(|i| i["id"].as_i64()) {
        Some(first) => issue_now(state, first).await.ok(),
        None => None,
    };
    shape::detail(&series_detail, &issues, first.as_ref())
        .ok_or_else(|| fail("Metron gave a series no name"))
}

/// Who made a series, from its first issue. With `kept_only` Metron is not
/// asked, and `None` says it has not been.
pub async fn makers(state: &AppState, id: i64, kept_only: bool) -> AppResult<Option<Vec<String>>> {
    let key = format!("makers:{id}");
    if let Some(names) = kept(state, &key).await? {
        return Ok(serde_json::from_value(names).ok());
    }
    if kept_only {
        return Ok(None);
    }
    let detail = detail(state, id).await?;
    keep(state, &key, &detail["authors"], 30).await?;
    Ok(serde_json::from_value(detail["authors"].clone()).ok())
}

/// A comic's universe and its reading order, for a title's page: the
/// universe its first issue names, with each of its series in order.
pub async fn reading_order(state: &AppState, series_id: i64) -> AppResult<Option<Value>> {
    let issues = issues(state, series_id, false).await?.unwrap_or_default();
    let Some(first) = issues.first().and_then(|i| i["id"].as_i64()) else {
        return Ok(None);
    };
    let first = issue(state, first).await?;
    let Some(universe_id) = shape::universe_of(&first) else {
        return Ok(None);
    };
    let found = universe(state, universe_id).await?;
    Ok(shape::universe_order(&found, series_id))
}

/// Comics for a search, as the Comics tab lists them, and whether Metron is
/// still being asked.
pub async fn search_listed(
    state: &AppState,
    user_id: i64,
    term: &str,
    kept_only: bool,
) -> (Vec<SearchItem>, bool) {
    if !enabled(state) || term.chars().count() < 2 {
        return (Vec::new(), false);
    }
    let data = if kept_only {
        match search(state, term, true).await {
            Ok(Some(data)) => data,
            Ok(None) => return (Vec::new(), true),
            Err(e) => {
                tracing::warn!(error = %e, "kept comics not read");
                return (Vec::new(), false);
            }
        }
    } else {
        let (owned, typed) = (state.clone(), term.to_string());
        let asking = tokio::spawn(async move { search(&owned, &typed, false).await });
        match tokio::time::timeout(SEARCH_WAIT, asking).await {
            Ok(Ok(Ok(Some(data)))) => data,
            Ok(Ok(Ok(None))) => return (Vec::new(), true),
            Ok(Ok(Err(e))) => {
                tracing::info!(error = %e, "Metron search failed");
                return (Vec::new(), false);
            }
            Ok(Err(e)) => {
                tracing::warn!(error = %e, "Metron search stopped");
                return (Vec::new(), false);
            }
            Err(_) => return (Vec::new(), true),
        }
    };
    let mut found = shape::listed(&data, term);
    if let Err(e) = crate::routes::search::annotate_library(state, user_id, &mut found).await {
        tracing::warn!(error = %e, "comics not marked with the library");
    }
    crate::ranking::mark(&mut found, term);
    shape::ranked(&mut found);
    (found, false)
}

// --- what a comic's page asks ------------------------------------------------

/// How long a page waits for Metron before it is answered "still loading"
/// and asks again.
const PAGE_WAIT: Duration = Duration::from_millis(1500);

/// Titles whose issues or universe are being asked of Metron, so a page
/// asking again does not ask twice.
static LOOKING: std::sync::Mutex<Vec<(i64, &'static str)>> = std::sync::Mutex::new(Vec::new());

/// A title's place in `LOOKING`, given back however its lookup ends.
struct Looking(i64, &'static str);

impl Looking {
    fn start(title_id: i64, what: &'static str) -> Option<Looking> {
        let mut looking = LOOKING.lock().ok()?;
        if looking.contains(&(title_id, what)) {
            return None;
        }
        looking.push((title_id, what));
        Some(Looking(title_id, what))
    }
}

impl Drop for Looking {
    fn drop(&mut self) {
        if let Ok(mut looking) = LOOKING.lock() {
            looking.retain(|l| *l != (self.0, self.1));
        }
    }
}

/// The Metron series a title is, when it is a comic.
async fn series_of(state: &AppState, title_id: i64) -> AppResult<Option<i64>> {
    let row = crate::catalog::get_title(&state.pool, title_id).await?;
    if row.kind != "comic" {
        return Ok(None);
    }
    let external = crate::catalog::externals(&state.pool, title_id).await?;
    Ok(external.metron.first().copied())
}

/// Runs `work` behind the page for at most `PAGE_WAIT`: its answer, or
/// `None` while it is still running (it goes on and keeps what it finds).
async fn behind<F>(title_id: i64, what: &'static str, work: F) -> Option<AppResult<Value>>
where
    F: std::future::Future<Output = AppResult<Value>> + Send + 'static,
{
    let looking = Looking::start(title_id, what)?;
    let task = tokio::spawn(async move {
        let _looking = looking;
        work.await
    });
    match tokio::time::timeout(PAGE_WAIT, task).await {
        Ok(Ok(found)) => Some(found),
        Ok(Err(e)) => Some(Err(fail(format!("lookup stopped: {e}")))),
        Err(_) => None,
    }
}

/// A comic's issues for its page, in reading order: `{ issues, pending }`.
/// Anything but a comic has none.
pub async fn page_issues(state: &AppState, title_id: i64) -> AppResult<Value> {
    let empty = json!({ "issues": [], "pending": false });
    let Some(series) = series_of(state, title_id).await? else {
        return Ok(empty);
    };
    let run = index::run(&state.pool, series).await?;
    if let Some(list) = run_issues(state, &run, true).await? {
        return Ok(json!({ "issues": shape::issues(&list), "pending": false }));
    }
    let owned = state.clone();
    let found = behind(title_id, "issues", async move {
        let list = run_issues(&owned, &run, false).await?.unwrap_or_default();
        Ok(json!(shape::issues(&list)))
    })
    .await;
    // The first hundred stand while the rest are read.
    let opening = first_issues(state, series).await.unwrap_or_default();
    Ok(match found {
        Some(Ok(list)) => json!({ "issues": list, "pending": false }),
        Some(Err(e)) => {
            tracing::info!(title_id, error = %e, "Metron issues not read");
            json!({ "issues": shape::issues(&opening), "pending": false, "partial": true })
        }
        None => json!({ "issues": shape::issues(&opening), "pending": true }),
    })
}

/// A comic's universe and the reading order of its series, for its page:
/// `{ order, pending }`, `order` null when it has none to show.
pub async fn page_universe(state: &AppState, title_id: i64) -> AppResult<Value> {
    let none = json!({ "order": null, "pending": false });
    let Some(series) = series_of(state, title_id).await? else {
        return Ok(none);
    };
    let owned = state.clone();
    let found = behind(title_id, "universe", async move {
        Ok(reading_order(&owned, series).await?.unwrap_or(Value::Null))
    })
    .await;
    let mut order = match found {
        Some(Ok(order)) => order,
        Some(Err(e)) => {
            tracing::info!(title_id, error = %e, "Metron universe not read");
            return Ok(none);
        }
        None => return Ok(json!({ "order": null, "pending": true })),
    };
    // Each series this Frog keeps carries its own id, so the page links there.
    if let Some(list) = order["series"].as_array_mut() {
        let wanted: Vec<(String, String)> = list
            .iter()
            .filter_map(|s| s["metron_id"].as_i64())
            .map(|id| ("metron".to_string(), id.to_string()))
            .collect();
        let kept = crate::store::catalogue_ids(&state.pool, &wanted).await?;
        for entry in list.iter_mut() {
            let key = entry["metron_id"].as_i64().map(|id| id.to_string());
            if let Some((_, _, id)) = kept.iter().find(|(_, k, _)| Some(k) == key.as_ref()) {
                entry["id"] = json!(id);
            }
        }
    }
    Ok(json!({ "order": order, "pending": false }))
}

#[cfg(test)]
mod tests {
    use super::{asked, Pace, DAY_FOR_PEOPLE, PER_DAY};

    #[test]
    fn reading_ahead_leaves_calls_for_people() {
        let mut pace = Pace {
            sent: std::collections::VecDeque::new(),
            day: Some(chrono::Utc::now().date_naive()),
            today: PER_DAY - DAY_FOR_PEOPLE,
        };
        let now = std::time::Instant::now();
        assert!(pace.wait(now, false).is_err(), "reading ahead stops here");
        assert_eq!(pace.wait(now, true), Ok(std::time::Duration::ZERO));
        pace.today = PER_DAY;
        assert!(pace.wait(now, true).is_err(), "the day is spent");
    }

    #[test]
    fn a_long_name_is_asked_without_its_article() {
        assert_eq!(asked("The  Sandman"), "sandman");
        assert_eq!(asked("the walking dead"), "walking dead");
        assert_eq!(asked("The Boys"), "the boys");
        assert_eq!(asked("Batman"), "batman");
    }
}
