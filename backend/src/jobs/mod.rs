//! Background worker: one table of jobs (`JOBS`), each on a task of its own,
//! all stopped together at shutdown.
//!
//! Deliberately small: expire sessions and sign-in failures, drop stale TMDB cache
//! rows, and re-pull episodes for shows that are still airing so new episodes
//! appear without anyone opening the page. Shorter loops beside it fill
//! credits and logos, build the Airing list once a day, work out air times
//! every few hours, sync AniList, report server failures, send
//! notifications the minute something comes out, and give badges.

use crate::clock::Stamp;
use chrono::Utc;
use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use crate::catalog;
use crate::state::AppState;

const TICK: Duration = Duration::from_secs(60 * 30);

/// Credits backfill runs far more often than the main tick, so a library from
/// before stats existed fills in within the hour rather than over days.
const CREDITS_TICK: Duration = Duration::from_secs(60 * 2);
const CREDITS_BATCH: i64 = 25;

/// How often the server jobs' log is read for new failures. The update timer
/// runs every 15 minutes, so this hears about a failed one well within that.
const OPS_TICK: Duration = Duration::from_secs(60 * 5);

/// Air times from AniList and TVmaze, a batch of shows at a time
/// (`crate::airtime`); each show is worked out again every few hours.
const AIRTIME_TICK: Duration = Duration::from_secs(60 * 2);

/// How often the Airing list is checked; it is built once a day.
const AIRING_TICK: Duration = Duration::from_secs(60 * 15);

/// Titles given TMDB's days back in one pass, after the switch of air-time
/// source (migration 202611111200_airing).
const RESTORE_BATCH: i64 = 10;

/// Notifications go out at the minute something airs.
const ANNOUNCE_TICK: Duration = Duration::from_secs(60);

/// Automatic badges: each account is looked at every minute, and worked out
/// again only when something it counts changed or its day turned over.
const BADGES_TICK: Duration = Duration::from_secs(60);

/// AniList runs on its own short loop: a change made in Frog should reach
/// AniList within a minute or two, not at the next half-hourly tick.
const ANILIST_TICK: Duration = Duration::from_secs(30);

/// How one run of a job ends: wait this long and run it again, or stop.
type Next = Option<Duration>;
type Run = fn(AppState) -> Pin<Box<dyn Future<Output = Next> + Send>>;

/// One thing the worker does over and over. Each job runs on a task of its
/// own, so a slow one (a long AniList sync, TMDB taking its time) never holds
/// up another, and decides after each run how long to wait.
struct Job {
    name: &'static str,
    run: Run,
}

/// Everything the worker does, in one place.
const JOBS: [Job; 20] = [
    Job {
        name: "housekeeping",
        run: |s| Box::pin(async move { housekeeping(&s).await }),
    },
    Job {
        name: "credits",
        run: |s| Box::pin(async move { credits(&s).await }),
    },
    Job {
        name: "anilist",
        run: |s| Box::pin(async move { sync_anilist(&s).await }),
    },
    Job {
        name: "ops",
        run: |s| Box::pin(async move { watch_ops(&s).await }),
    },
    Job {
        name: "air times",
        run: |s| Box::pin(async move { fill_airtimes(&s).await }),
    },
    Job {
        name: "airing",
        run: |s| Box::pin(async move { build_airing(&s).await }),
    },
    Job {
        name: "notifications",
        run: |s| Box::pin(async move { announce(&s).await }),
    },
    Job {
        name: "badges",
        run: |s| Box::pin(async move { give_badges(&s).await }),
    },
    Job {
        name: "events",
        run: |s| Box::pin(async move { events(&s).await }),
    },
    Job {
        name: "watch orders",
        run: |s| Box::pin(async move { watch_orders(&s).await }),
    },
    Job {
        name: "uptime",
        run: |s| Box::pin(async move { check_uptime(&s).await }),
    },
    Job {
        name: "books",
        run: |s| Box::pin(async move { read_books_ahead(&s).await }),
    },
    Job {
        name: "known names",
        run: |s| Box::pin(async move { read_known_names(&s).await }),
    },
    Job {
        name: "book series",
        run: |s| Box::pin(async move { read_series_ahead(&s).await }),
    },
    Job {
        name: "indexnow",
        run: |s| Box::pin(async move { crate::indexnow::flush(&s).await }),
    },
    Job {
        name: "sitemap",
        run: |s| Box::pin(async move { write_sitemap(&s).await }),
    },
    Job {
        name: "older books",
        run: |s| Box::pin(async move { move_older_books(&s).await }),
    },
    Job {
        name: "comics",
        run: |s| Box::pin(async move { read_comics_ahead(&s).await }),
    },
    Job {
        name: "popular comics",
        run: |s| Box::pin(async move { prepare_popular_comics(&s).await }),
    },
    Job {
        name: "manga volumes",
        run: |s| Box::pin(async move { read_manga_volumes(&s).await }),
    },
];

pub fn spawn(state: AppState) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        // Give the HTTP server a moment before the first sweep.
        tokio::time::sleep(Duration::from_secs(5)).await;
        // Dropped with this task at shutdown, which aborts every job.
        let mut jobs = tokio::task::JoinSet::new();
        for job in &JOBS {
            let state = state.clone();
            jobs.spawn(async move {
                while let Some(wait) = (job.run)(state.clone()).await {
                    tokio::time::sleep(wait).await;
                }
                tracing::debug!(job = job.name, "job stopped");
            });
        }
        // Once at startup.
        let twins = state.clone();
        jobs.spawn(async move {
            merge_twins(&twins).await;
        });
        while let Some(done) = jobs.join_next().await {
            if let Err(e) = done {
                tracing::error!(error = %e, "a worker job ended");
            }
        }
    })
}

/// Plain-text TMDB answers packed per tick: the 10,000 on the live server
/// take about half a day at this pace, each tick a short write.
const PACK_BATCH: i64 = 500;

/// How long a TMDB answer past its time is kept for when TMDB cannot be reached.
const STALE_TMDB_DAYS: i64 = 7;

async fn housekeeping(state: &AppState) -> Next {
    if let Err(e) = tick(state).await {
        tracing::warn!(error = %e, "worker tick failed");
    }
    Some(TICK)
}

async fn tick(state: &AppState) -> anyhow::Result<()> {
    state.login_failures.sweep();
    state.reset_failures.sweep();
    state.token_failures.sweep();
    state.sign_ups.sweep();
    state.visitors.sweep();
    state.pictures.sweep();
    state.emails.sweep();
    crate::reset::purge_expired(&state.pool).await?;
    crate::signup::purge_expired(&state.pool).await?;

    crate::inbox::trim(&state.pool).await?;
    crate::admin_log::trim(&state.pool).await?;

    let expired = crate::auth::purge_expired_sessions(&state.pool).await?;
    if expired > 0 {
        tracing::info!(expired, "purged expired sessions");
    }

    // Stale answers stand in while TMDB is down, which a week covers; kept a
    // month they were half the cache on a small server (120 MB of 250).
    let dropped = sqlx::query("DELETE FROM tmdb_cache WHERE expires_at < ?")
        .bind((Utc::now() - chrono::Duration::days(STALE_TMDB_DAYS)).stamp())
        .execute(&state.pool)
        .await?
        .rows_affected();
    if dropped > 0 {
        tracing::debug!(dropped, "pruned stale TMDB cache rows");
    }
    // Answers kept as plain text before they were packed, a batch a tick.
    match crate::tmdb::pack_older(&state.pool, PACK_BATCH).await {
        Ok(packed) if packed > 0 => tracing::info!(packed, "packed cached TMDB answers"),
        Ok(_) => {}
        Err(e) => tracing::warn!(error = %e, "cached TMDB answers could not be packed"),
    }

    // The picture cache to its budget. A failure leaves it as it was until
    // the next tick, which is all that is at stake.
    match crate::images::evict(&state.pool, crate::images::budget_bytes(), Utc::now()).await {
        Ok(gone) if gone.pictures > 0 => {
            tracing::info!(
                pictures = gone.pictures,
                bytes = gone.bytes,
                "picture cache trimmed"
            )
        }
        Ok(_) => {}
        Err(e) => tracing::warn!(error = %e, "picture cache could not be trimmed"),
    }

    crate::ratings::refresh_due(state).await;
    fill_missing_episodes(state).await;
    refresh_airing_shows(state).await;
    Ok(())
}

/// A page view queues its title; this is how long it may wait to be taken
/// up when nothing else is queued. One read of a small table.
const WATCH_ORDER_TICK: Duration = Duration::from_secs(5);

/// Watch orders pages asked for: soon after the asking while there are
/// more, a quiet check otherwise.
async fn watch_orders(state: &AppState) -> Next {
    let done = crate::watch_order::build::work(state).await;
    if done > 0 {
        Some(Duration::from_secs(2))
    } else {
        Some(WATCH_ORDER_TICK)
    }
}

async fn fill_airtimes(state: &AppState) -> Next {
    // Which AniList media is which TMDB show, for anime air times. Kept
    // fresh by the AniList sync too; this covers an instance without it.
    let api = crate::anilist::Api::public(state);
    if let Err(e) = crate::anilist::ensure_map(state, api.client).await {
        tracing::debug!(error = %e, "anime map not refreshed");
    }
    restore_tmdb_days(state).await;
    let done = crate::airtime::refresh_due(state).await;
    if done > 0 {
        tracing::debug!(done, "air times worked out");
    }
    // A whole batch means more are waiting, as after the day's list is
    // built: carry on, paced by the providers themselves.
    if (done as i64) < crate::airtime::BATCH {
        Some(AIRTIME_TICK)
    } else {
        Some(Duration::from_secs(5))
    }
}

async fn build_airing(state: &AppState) -> Next {
    crate::airing::refresh_if_due(state).await;
    crate::airtime::schedules_if_due(state).await;
    Some(AIRING_TICK)
}

/// Episodes whose day an earlier air-time source wrote over TMDB's: read
/// their seasons from TMDB again, which writes TMDB's day back.
pub async fn restore_tmdb_days(state: &AppState) -> usize {
    let rows: Vec<(i64,)> = sqlx::query_as(
        "SELECT DISTINCT title_id FROM episode WHERE air_source = 'restore' LIMIT ?",
    )
    .bind(RESTORE_BATCH)
    .fetch_all(&state.pool)
    .await
    .unwrap_or_default();
    let mut done = 0;
    for (title_id,) in rows {
        match catalog::load_answered(state, title_id).await {
            Ok((_, detail)) => {
                if let Err(e) = catalog::sync_all_seasons(state, title_id, &detail).await {
                    tracing::debug!(title_id, error = %e, "TMDB days not restored yet");
                    break;
                }
            }
            Err(crate::error::AppError::NotFound(_)) => {}
            Err(e) => {
                tracing::debug!(title_id, error = %e, "TMDB days not restored yet");
                break;
            }
        }
        // Whatever TMDB had is written; the mark has done its job. Its times
        // are worked out next, not hours later: they were skipped while it
        // was marked.
        let _ = sqlx::query(
            "UPDATE episode SET air_source = NULL WHERE title_id = ? AND air_source = 'restore'",
        )
        .bind(title_id)
        .execute(&state.pool)
        .await;
        if let Ok(Some(catalog::ExternalId::Tmdb { id, .. })) =
            catalog::primary(&state.pool, title_id).await
        {
            let _ = crate::airtime::mark_due(&state.pool, id).await;
        }
        reconcile_everyone(state, title_id).await;
        done += 1;
    }
    done
}

async fn announce(state: &AppState) -> Next {
    if let Err(e) = crate::announce::run(state, Utc::now()).await {
        tracing::warn!(error = %e, "notifications failed");
    }
    if let Err(e) = crate::digest::run(state, Utc::now()).await {
        tracing::warn!(error = %e, "weekly digest failed");
    }
    Some(ANNOUNCE_TICK)
}

/// The badge catalogue is in the `badge` table: brought there by the
/// first run of `give_badges`.
static BADGES_SEEDED: AtomicBool = AtomicBool::new(false);

/// Badges Frog gives on its own (`crate::awards`). The catalogue is brought
/// into the `badge` table first, then accounts are worked out every run.
async fn give_badges(state: &AppState) -> Next {
    if !BADGES_SEEDED.load(Ordering::Relaxed) {
        if let Err(e) = crate::awards::give::seed(&state.pool).await {
            tracing::warn!(error = %e, "the automatic badges could not be set up");
            return Some(TICK);
        }
        BADGES_SEEDED.store(true, Ordering::Relaxed);
    }
    if let Err(e) = crate::awards::tick(state).await {
        tracing::warn!(error = %e, "badges failed");
    }
    Some(BADGES_TICK)
}

/// Events: the day each opens, its badge, the three notifications as zero
/// comes, and taking it away a week after (`crate::events::sync`).
const EVENTS_TICK: Duration = Duration::from_secs(60);

async fn events(state: &AppState) -> Next {
    if let Err(e) = crate::events::sync::tick(state).await {
        tracing::warn!(error = %e, "events failed");
    }
    Some(EVENTS_TICK)
}

async fn sync_anilist(state: &AppState) -> Next {
    state.config.anilist.as_ref()?;
    match crate::anilist::due(&state.pool).await {
        Ok(users) => {
            for user_id in users {
                let _ = crate::anilist::sync_user(state, user_id).await;
            }
        }
        Err(e) => tracing::warn!(error = %e, "could not list AniList accounts"),
    }
    // Looked at twice a minute; `due` decides who is actually synced.
    Some(ANILIST_TICK)
}

/// Ask every service the status page lists, one after another, so a slow one
/// only delays this job.
async fn check_uptime(state: &AppState) -> Next {
    for (name, url) in crate::uptime::PROBES {
        let check = crate::uptime::probe(&state.http, url).await;
        state.uptime.record(name, check);
    }
    state
        .uptime
        .set_oracle(crate::uptime::oracle(&state.http).await);
    Some(crate::uptime::EVERY)
}

async fn watch_ops(state: &AppState) -> Next {
    if let Err(e) = report_ops_failures(state).await {
        tracing::warn!(error = %e, "could not report server failures");
    }
    Some(OPS_TICK)
}

/// Tell every administrator, once each, about failures the deploy scripts
/// recorded since they were last told (see `crate::ops::new_failures`).
/// Returns how many failures each administrator was told about.
pub async fn report_ops_failures(state: &AppState) -> anyhow::Result<Vec<(i64, usize)>> {
    let events = crate::ops::read(&state.config.database_url);
    if events.is_empty() {
        return Ok(Vec::new());
    }
    let admins: Vec<(i64,)> =
        sqlx::query_as("SELECT id FROM app_user WHERE role IN ('owner', 'admin') AND disabled = 0")
            .fetch_all(&state.pool)
            .await?;

    let mut told = Vec::with_capacity(admins.len());
    for (user_id,) in admins {
        let seen: Option<(String,)> =
            sqlx::query_as("SELECT value FROM app_setting WHERE user_id = ? AND key = 'ops_seen'")
                .bind(user_id)
                .fetch_optional(&state.pool)
                .await?;
        let (failures, mark) =
            crate::ops::new_failures(&events, seen.as_ref().map(|s| s.0.as_str()));

        // Every browser out of reach: keep the mark where it was and try again
        // next time, as new-episode alerts do.
        let mut unreachable = false;
        for f in &failures {
            let payload = crate::ops::payload(f);
            // On the page as well, once per failure, whether or not a browser is subscribed.
            crate::inbox::record(
                &state.pool,
                user_id,
                &crate::inbox::Event {
                    kind: crate::inbox::OPS,
                    payload: serde_json::json!({ "title": payload["title"], "body": payload["body"] }),
                    ref_key: Some(format!("ops:{}:{}", f.kind, f.at)),
                    ..Default::default()
                },
            )
            .await?;
            let result = crate::push::broadcast(state, user_id, &payload).await?;
            if result.sent == 0 && result.failed > 0 {
                unreachable = true;
                break;
            }
        }
        if unreachable {
            continue;
        }

        if let Some(mark) = mark {
            sqlx::query(
                "INSERT INTO app_setting (user_id, key, value, updated_at)
                 VALUES (?, 'ops_seen', ?, ?)
                 ON CONFLICT (user_id, key) DO UPDATE SET
                    value = excluded.value,
                    updated_at = excluded.updated_at",
            )
            .bind(user_id)
            .bind(&mark)
            .bind(Utc::now().stamp())
            .execute(&state.pool)
            .await?;
        }
        if !failures.is_empty() {
            tracing::info!(
                user_id,
                failures = failures.len(),
                "told an administrator about server failures"
            );
        }
        told.push((user_id, failures.len()));
    }
    Ok(told)
}

/// Read the best read books into the index, a page at a time, so a search
/// answers from it (`openlibrary::index`). An instance that is not set up
/// (no TMDB key, which is also how the test suites run) reads nothing ahead:
/// it would only be calls nobody asked for. Nor with Hardcover's key:
/// Hardcover answers a book search then, and the index is only read when
/// it lists nothing or fails.
async fn read_books_ahead(state: &AppState) -> Next {
    if state.config.tmdb_api_key.is_empty() || crate::hardcover::enabled(state) {
        return None;
    }
    Some(crate::openlibrary::index::fill_or_wait(state).await)
}

/// The best known names, which a misspelt search is put right by
/// (`spelling`). Not on an instance that is not set up.
async fn read_known_names(state: &AppState) -> Next {
    if state.config.tmdb_api_key.is_empty() {
        return None;
    }
    Some(crate::spelling::fill_or_wait(state).await)
}

/// Ask Wikidata which series the books in the index are part of, where
/// Open Library does not say (`openlibrary::series`). Not on an instance
/// that is not set up, nor with Hardcover's key, as above.
async fn read_series_ahead(state: &AppState) -> Next {
    if state.config.tmdb_api_key.is_empty() || crate::hardcover::enabled(state) {
        return None;
    }
    Some(crate::openlibrary::series::fill_or_wait(state).await)
}

/// How long between two passes while older books wait, and once none do.
const OLDER_BOOKS_TICK: Duration = Duration::from_secs(60);
const OLDER_BOOKS_REST: Duration = Duration::from_secs(60 * 60 * 6);

/// Books kept from Open Library, moved to Hardcover (`older_books`). Only
/// with its key, and not on an instance that is not set up, as above.
async fn move_older_books(state: &AppState) -> Next {
    if state.config.tmdb_api_key.is_empty() || !crate::hardcover::enabled(state) {
        return None;
    }
    if crate::older_books::move_due(state).await > 0 {
        Some(OLDER_BOOKS_TICK)
    } else {
        Some(OLDER_BOOKS_REST)
    }
}

/// Metron's list of series, read ahead of any search (`metron::index`).
/// Not on an instance that is not set up, or without Metron's key.
async fn read_comics_ahead(state: &AppState) -> Next {
    if state.config.tmdb_api_key.is_empty() || !crate::metron::enabled(state) {
        return None;
    }
    Some(crate::metron::index::fill_or_wait(state).await)
}

/// How often the sitemap is written again.
const SITEMAP: Duration = Duration::from_secs(6 * 60 * 60);

/// The sitemap, ready before a crawler asks: it reads every credit Frog keeps,
/// which took the live server 13 s a time on 2026-12-28. Not on an instance
/// without a public address, which has none.
async fn write_sitemap(state: &AppState) -> Next {
    let app = crate::brand::links().app.as_deref()?;
    if let Err(e) = crate::seo::prepare_sitemap(state, app).await {
        tracing::warn!(error = %e, "the sitemap could not be written");
    }
    Some(SITEMAP)
}

/// How often the Comics tab's first list is put together again: what is
/// known of Metron's series grows for the first hours.
const POPULAR_COMICS: Duration = Duration::from_secs(60 * 60);

/// The Comics tab before anything is typed (`comics::popular`), ready before
/// anyone opens it. Not on an instance that is not set up, or without
/// Hardcover's key.
async fn prepare_popular_comics(state: &AppState) -> Next {
    if state.config.tmdb_api_key.is_empty() || !crate::hardcover::enabled(state) {
        return None;
    }
    if let Err(e) = crate::comics::prepare(state).await {
        tracing::info!(error = %e, "the most read comics not put together");
    }
    Some(POPULAR_COMICS)
}

/// Between two manga while some wait, once none do, and after Wikipedia did
/// not answer.
const VOLUMES_TICK: Duration = Duration::from_secs(30);
const VOLUMES_REST: Duration = Duration::from_secs(60 * 15);
const VOLUMES_AFTER_NO_ANSWER: Duration = Duration::from_secs(60 * 10);

/// Which chapters the volumes of the manga people keep hold (`wikipedia`),
/// so the Bookshelf and Activity can say a volume is finished without
/// anybody opening its page. Not on an instance that is not set up.
async fn read_manga_volumes(state: &AppState) -> Next {
    if state.config.tmdb_api_key.is_empty() {
        return None;
    }
    if let Err(e) = crate::volumes::gather_strays(state).await {
        tracing::warn!(error = %e, "volumes kept as books not joined to their manga");
    }
    if let Err(e) = crate::volumes::gather_doubles(state).await {
        tracing::info!(error = %e, "doubles of AniList's titles not joined to them");
    }
    // Their covers, for the reader's library to show the volume they are on.
    let covers = if crate::hardcover::enabled(state) {
        crate::volumes::read_ahead(state).await.unwrap_or_else(|e| {
            tracing::info!(error = %e, "a title's volumes not looked up");
            false
        })
    } else {
        false
    };
    Some(match crate::wikipedia::read_due(state).await {
        Ok(more) if more || covers => VOLUMES_TICK,
        Ok(_) => VOLUMES_REST,
        Err(e) => {
            tracing::info!(error = %e, "a manga's volumes not read");
            VOLUMES_AFTER_NO_ANSWER
        }
    })
}

async fn credits(state: &AppState) -> Next {
    backfill_credits_once(state).await;
    backfill_origins_once(state).await;
    backfill_quality_once(state).await;
    Some(CREDITS_TICK)
}

/// Give titles kept from before the quality gate their verdict: each is
/// read again from its provider, as opening it would, which records it. One
/// that no provider answers for any more keeps being listed as it was.
pub async fn backfill_quality_once(state: &AppState) -> usize {
    let rows: Vec<(i64,)> = sqlx::query_as(
        "SELECT id FROM title WHERE quality_tier IS NULL AND merged_into IS NULL ORDER BY id LIMIT ?",
    )
    .bind(CREDITS_BATCH)
    .fetch_all(&state.pool)
    .await
    .unwrap_or_default();
    let mut done = 0;
    for (title_id,) in rows {
        let source = match catalog::primary(&state.pool, title_id).await {
            Ok(source) => source,
            Err(e) => {
                tracing::debug!(title_id, error = %e, "quality backfill paused");
                break;
            }
        };
        if let Some(source) = source {
            if let Err(e) = catalog::ensure(state, &source).await {
                tracing::debug!(title_id, error = %e, "quality backfill paused");
                break;
            }
        }
        let unjudged = sqlx::query(
            "UPDATE title SET quality_tier = 'listable', quality_reason = 'unchecked'
              WHERE id = ? AND quality_tier IS NULL",
        )
        .bind(title_id)
        .execute(&state.pool)
        .await;
        if unjudged.is_err() {
            break;
        }
        done += 1;
    }
    if done > 0 {
        tracing::info!(done, "judged older titles for listing");
    }
    done
}

/// Fill in where a title comes from and its language for titles stored
/// before Frog kept them, from the cached detail as the credits are.
pub async fn backfill_origins_once(state: &AppState) -> usize {
    if !state.tmdb.is_configured() {
        return 0;
    }
    let rows: Vec<(i64,)> = sqlx::query_as(
        "SELECT t.id
           FROM title t
           JOIN title_external x ON x.title_id = t.id AND x.provider IN ('tmdb', 'anilist')
                                AND x.is_primary = 1
          WHERE t.original_language IS NULL AND t.merged_into IS NULL
            AND EXISTS (SELECT 1 FROM library_entry l WHERE l.title_id = t.id)
          ORDER BY x.provider = 'anilist'
          LIMIT ?",
    )
    .bind(CREDITS_BATCH)
    .fetch_all(&state.pool)
    .await
    .unwrap_or_default();
    let mut done = 0;
    for (title_id,) in rows {
        let stored = match catalog::load_answered(state, title_id).await {
            Ok((_, detail)) => catalog::store_origin(&state.pool, title_id, &detail).await,
            Err(e) => Err(e),
        };
        if let Err(e) = stored {
            tracing::debug!(title_id, error = %e, "origin backfill paused");
            break;
        }
        done += 1;
    }
    if done > 0 {
        tracing::info!(done, "stored origins for older titles");
    }
    done
}

/// AniList-only films, and series' first seasons, that TMDB has too, from
/// before opening one checked: each account's history moves to TMDB's title
/// and the copy points there, so nobody sees the same title twice. Once a
/// start; one someone's AniList list keeps is left to the sync, which places
/// it by the same rule and would otherwise bring the copy back.
pub async fn merge_twins(state: &AppState) -> usize {
    if !state.tmdb.is_configured() {
        return 0;
    }
    let copies: Vec<(i64, String, String)> = sqlx::query_as(
        "SELECT t.id, x.external_id, t.kind
           FROM title t
           JOIN title_external x ON x.title_id = t.id AND x.provider = 'anilist' AND x.is_primary = 1
                              WHERE t.kind IN ('movie', 'tv') AND t.merged_into IS NULL
            -- Somebody undid this merge: it stays apart.
            AND NOT EXISTS (SELECT 1 FROM title_merge m
                             WHERE m.from_title = t.id AND m.undone_at IS NOT NULL)",
    )
    .fetch_all(&state.pool)
    .await
    .unwrap_or_default();

    let mut merged = 0;
    for (from, media_id, kind) in copies {
        let listed: Option<(i64,)> =
            sqlx::query_as("SELECT user_id FROM anilist_entry WHERE media_id = ? LIMIT 1")
                .bind(media_id.parse::<i64>().unwrap_or(0))
                .fetch_optional(&state.pool)
                .await
                .unwrap_or(None);
        if listed.is_some() {
            continue;
        }
        let to = match catalog::twin_of(state, from).await {
            Ok(Some(to)) => to,
            Ok(None) => continue,
            Err(e) => {
                tracing::debug!(title_id = from, error = %e, "duplicates paused");
                break;
            }
        };
        let reason = if kind == "tv" {
            // Its episodes' watches go to the same episodes there first.
            if let Err(e) = crate::store::move_first_season_watches(&state.pool, from, to).await {
                tracing::warn!(from, to, error = %e, "could not move a duplicate show's watches");
                continue;
            }
            "the same show on TMDB"
        } else {
            "the same film on TMDB"
        };
        match crate::store::merge_copy(&state.pool, from, to, reason).await {
            Ok(()) => merged += 1,
            Err(e) => tracing::warn!(from, to, error = %e, "could not merge a duplicate title"),
        }
    }
    if merged > 0 {
        tracing::info!(
            merged,
            "merged AniList titles into the TMDB titles they are"
        );
    }
    merged
}

/// Fill in credits for titles stored before they were kept. Most details are
/// still in the TMDB cache, so this rarely touches the network.
pub async fn backfill_credits_once(state: &AppState) -> usize {
    if !state.tmdb.is_configured() {
        return 0;
    }
    // Only titles TMDB supplies: an AniList title's credits come with its
    // detail.
    let rows: Vec<(i64,)> = sqlx::query_as(
        "SELECT t.id
           FROM title t
           JOIN title_external x ON x.title_id = t.id AND x.provider = 'tmdb' AND x.is_primary = 1
          WHERE t.people_synced_at IS NULL
            AND (EXISTS (SELECT 1 FROM library_entry l WHERE l.title_id = t.id)
                 OR EXISTS (SELECT 1 FROM watch_event w WHERE w.title_id = t.id))
          LIMIT ?",
    )
    .bind(CREDITS_BATCH)
    .fetch_all(&state.pool)
    .await
    .unwrap_or_default();

    let mut done = 0;
    for (title_id,) in rows {
        // `load_answered` opens a title already stored from the cached detail without
        // storing anything, so the credits are written here from what it
        // returns; that also marks the title, which a title that answered
        // with nobody would otherwise never be.
        let stored = match catalog::load_answered(state, title_id).await {
            Ok((_, detail)) => catalog::store_credits(&state.pool, title_id, &detail).await,
            Err(e) => Err(e),
        };
        match stored {
            Ok(()) => done += 1,
            Err(e) => {
                // Most likely offline; the rest of the batch would fail too.
                tracing::debug!(title_id, error = %e, "credits backfill paused");
                break;
            }
        }
    }
    if done > 0 {
        tracing::info!(done, "stored credits for older titles");
    }
    done
}

/// Shows read again per housekeeping tick (every thirty minutes): 80 an
/// hour keeps a few hundred followed shows inside their six hours.
const REFRESH_BATCH: i64 = 40;

/// Read again the shows people follow, from TMDB itself (`catalog::refresh_show`).
/// Six hours between refreshes is well inside TMDB's rate limits even with a
/// few hundred shows.
async fn refresh_airing_shows(state: &AppState) {
    if !state.tmdb.is_configured() {
        return;
    }

    // Every six hours, and every two for a show with an episode due around
    // now, which go first: an episode's day or moment often settles only in
    // its last hours, and its notification waits on it. A show TMDB calls
    // ended or cancelled is read once a week, so a revival's new season is
    // still found, and announced, without anyone opening its page.
    let cutoff = (Utc::now() - chrono::Duration::hours(6)).stamp();
    let soon_cutoff = (Utc::now() - chrono::Duration::hours(2)).stamp();
    let ended_cutoff = (Utc::now() - chrono::Duration::days(7)).stamp();
    let rows: Vec<(i64,)> = sqlx::query_as(
        "SELECT DISTINCT t.id
           FROM library_entry l
           JOIN title t ON t.id = l.title_id
           LEFT JOIN (SELECT DISTINCT title_id FROM episode
                       WHERE season_number > 0
                         AND air_date BETWEEN date('now', '-1 day') AND date('now', '+1 day')) soon
             ON soon.title_id = t.id
          WHERE t.kind = 'tv'
            AND l.status IN ('watching', 'paused', 'planned', 'completed')
            AND (COALESCE(t.refreshed_at, '') < ?3
                 OR (COALESCE(t.tmdb_status, '') NOT IN ('Ended', 'Canceled')
                     AND (COALESCE(t.refreshed_at, '') < ?1
                          OR (soon.title_id IS NOT NULL
                              AND COALESCE(t.refreshed_at, '') < ?2))))
          ORDER BY soon.title_id IS NULL, COALESCE(t.refreshed_at, '')
          LIMIT ?4",
    )
    .bind(&cutoff)
    .bind(&soon_cutoff)
    .bind(&ended_cutoff)
    .bind(REFRESH_BATCH)
    .fetch_all(&state.pool)
    .await
    .unwrap_or_default();

    for (title_id,) in rows {
        // From whichever provider the show comes from: TMDB, or AniList.
        match catalog::refresh_show(state, title_id).await {
            // New episodes out, or a season ended: everyone with the show
            // gets the status that now fits.
            Ok(()) => reconcile_everyone(state, title_id).await,
            Err(e) => tracing::warn!(title_id, error = %e, "show refresh failed"),
        }
    }
}

async fn reconcile_everyone(state: &AppState, title_id: i64) {
    let people: Vec<(i64,)> =
        sqlx::query_as("SELECT user_id FROM library_entry WHERE title_id = ?")
            .bind(title_id)
            .fetch_all(&state.pool)
            .await
            .unwrap_or_default();
    for (user_id,) in people {
        if let Err(e) = crate::release::reconcile(&state.pool, user_id, title_id).await {
            tracing::warn!(title_id, error = %e, "status refresh failed");
        }
    }
}

/// Shows somebody tracks with no episodes listed, whatever TMDB says of them:
/// a show that has ended is left out of the refresh above, and an older import
/// could leave one like this. Random, so one with nothing on TMDB holds up no
/// other.
async fn fill_missing_episodes(state: &AppState) {
    if !state.tmdb.is_configured() {
        return;
    }
    let rows: Vec<(i64,)> = sqlx::query_as(
        "SELECT DISTINCT t.id FROM library_entry l JOIN title t ON t.id = l.title_id
           JOIN title_external x ON x.title_id = t.id AND x.provider = 'tmdb'
                                AND x.is_primary = 1
          WHERE t.kind = 'tv'
            AND NOT EXISTS (SELECT 1 FROM episode e WHERE e.title_id = t.id)
          ORDER BY RANDOM()
          LIMIT 25",
    )
    .fetch_all(&state.pool)
    .await
    .unwrap_or_default();
    for (title_id,) in rows {
        match catalog::ensure_episodes(state, title_id, None).await {
            Ok(()) => reconcile_everyone(state, title_id).await,
            Err(e) => tracing::warn!(title_id, error = %e, "episodes not listed"),
        }
    }
}
