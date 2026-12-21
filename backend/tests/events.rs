//! Events: one is made for a film with its badge, Home shows it to whoever
//! has not hidden it, the most anticipated first, the confetti is marked
//! once, Off hides it from everyone, an administrator's Remove keeps it
//! away, Opening Night means what it says, and once over the event goes
//! while its badge stays with whoever earned it, or goes too. The moment it opens is pinned relative
//! to now in each test, so none of them depends on the day they run.

use chrono::{Duration, Utc};
use frog::clock::Stamp;
use std::collections::HashSet;

use frog::awards;
use frog::config::Config;
use frog::events::{self, badge, make, records, sync, view};
use frog::state::AppState;
use frog::store::ItemFacts;

mod common;

struct Harness {
    state: AppState,
    _dir: tempfile::TempDir,
    event: i64,
    slug: String,
    target: i64,
}

impl Harness {
    async fn new() -> Self {
        let dir = tempfile::tempdir().expect("temp dir");
        let url = format!(
            "sqlite:{}?mode=rwc",
            dir.path()
                .join("test.db")
                .to_string_lossy()
                .replace('\\', "/")
        );
        let config = Config {
            tmdb_api_key: String::new(),
            database_url: url.clone(),
            bind: "127.0.0.1:0".parse().unwrap(),
            static_dir: dir.path().join("static"),
            region: "BE".into(),
            language: "en-US".into(),
            admin_username: None,
            admin_password: None,
            secure_cookies: false,
            session_days: 7,
            anilist: None,
            fanart: None,
            tvmaze_url: "http://127.0.0.1:9".into(),
            books: frog::config::BookSources::offline(),
            turnstile: None,
            extension_releases: "http://127.0.0.1:9".into(),
            mdblist: None,
        };
        let pool = frog::db::connect(&url).await.expect("database");
        let state = AppState::new(pool, config);
        common::add_title_seed(&state).await;
        awards::give::seed(&state.pool).await.expect("seed");

        let target = seed(&state, "movie", 555_001, "Avengers: Doomsday").await;
        let row = event(&state, target, "doomsday", "Doomsday", 80.0).await;
        Self {
            state,
            _dir: dir,
            event: row.id,
            slug: row.slug,
            target,
        }
    }

    async fn user(&self, name: &str) -> i64 {
        let (id,): (i64,) = sqlx::query_as(
            "INSERT INTO app_user (username, password_hash, role, created_at, profile_public)
             VALUES (?, 'x', 'user', ?, 1) RETURNING id",
        )
        .bind(name)
        .bind(Utc::now().stamp())
        .fetch_one(&self.state.pool)
        .await
        .unwrap();
        frog::announce::set_time_zone(&self.state.pool, id, "UTC")
            .await
            .unwrap();
        id
    }

    async fn opens(&self, at: chrono::DateTime<Utc>) {
        records::set_pinned(&self.state.pool, self.event, Some(at))
            .await
            .unwrap();
    }

    /// A watch of the film, recorded `how` as it was watched.
    async fn watch(&self, user: i64, at: chrono::DateTime<Utc>, how: &str) {
        sqlx::query(
            "INSERT OR IGNORE INTO library_entry (user_id, title_id, status, added_at, updated_at)
             VALUES (?, ?, 'completed', '2026-01-01T00:00:00Z', '2026-01-01T00:00:00Z')",
        )
        .bind(user)
        .bind(self.target)
        .execute(&self.state.pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO watch_event (user_id, title_id, episode_id, watched_at, source,
                                      logged_at, logged_how)
             VALUES (?, ?, NULL, ?, 'manual', ?, ?)",
        )
        .bind(user)
        .bind(self.target)
        .bind(at.stamp())
        .bind(at.stamp())
        .bind(how)
        .execute(&self.state.pool)
        .await
        .unwrap();
    }

    async fn home(&self, user: i64) -> Vec<serde_json::Value> {
        let facts = ItemFacts::load(&self.state.pool, user).await.unwrap();
        view::for_home(&self.state.pool, user, &facts)
            .await
            .unwrap()
    }

    async fn held(&self, user: i64) -> HashSet<String> {
        let rows: Vec<(String,)> = sqlx::query_as(
            "SELECT b.rule FROM badge_award a JOIN badge b ON b.id = a.badge_id
              WHERE a.user_id = ? AND b.rule IS NOT NULL",
        )
        .bind(user)
        .fetch_all(&self.state.pool)
        .await
        .unwrap();
        rows.into_iter().map(|(r,)| r).collect()
    }

    async fn notices(&self, user: i64) -> Vec<String> {
        let rows: Vec<(String,)> =
            sqlx::query_as("SELECT payload FROM notification WHERE user_id = ? AND kind = 'event'")
                .bind(user)
                .fetch_all(&self.state.pool)
                .await
                .unwrap();
        rows.into_iter().map(|(p,)| p).collect()
    }
}

/// An event for a film opening in ten days, as the worker makes one from
/// TMDB's lists (which a test cannot reach), its badge drawn.
async fn event(
    state: &AppState,
    title_id: i64,
    slug: &str,
    name: &str,
    popularity: f64,
) -> records::EventRow {
    records::create(
        &state.pool,
        &records::NewEvent {
            slug,
            title_id,
            name,
            season: None,
            opens: "cinemas",
            day: (Utc::now() + Duration::days(10)).date_naive(),
            popularity,
            in_cinemas: false,
        },
    )
    .await
    .expect("made");
    let row = records::by_slug(&state.pool, slug)
        .await
        .unwrap()
        .expect("kept");
    badge::ensure(state, &row, title_id).await.expect("badge");
    row
}

async fn seed(state: &AppState, kind: &str, tmdb: i64, name: &str) -> i64 {
    if let Some(id) = common::existing_id(state, tmdb).await {
        return id;
    }
    sqlx::query(
        "INSERT INTO title_seed (kind, tmdb_id, name, runtime, release_date)
         VALUES (?, ?, ?, 120, '2020-01-01')",
    )
    .bind(kind)
    .bind(tmdb)
    .bind(name)
    .execute(&state.pool)
    .await
    .unwrap();
    let (id,): (i64,) = sqlx::query_as("SELECT MAX(id) FROM title")
        .fetch_one(&state.pool)
        .await
        .unwrap();
    id
}

#[tokio::test]
async fn an_event_is_made_for_a_film_with_its_badge() {
    let h = Harness::new().await;
    assert_eq!(h.slug, "doomsday");
    let row = records::by_slug(&h.state.pool, &h.slug)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(row.opens(), "cinemas");
    assert_eq!(row.title_id, Some(h.target));

    let (name, about, large, small): (String, String, i64, i64) = sqlx::query_as(
        "SELECT name, description, length(large), length(small) FROM badge WHERE rule = ?",
    )
    .bind(events::badge_key(&h.slug))
    .fetch_one(&h.state.pool)
    .await
    .expect("its badge");
    assert_eq!(name, "Opening Night: Doomsday");
    assert_eq!(about, "Saw Avengers: Doomsday while it was in cinemas.");
    assert!(large > 0 && small > 0, "drawn and kept");

    // One event a film, also once an administrator took it away.
    let again = make::automatic(&h.state, h.target, 90.0, true).await;
    assert_eq!(again.unwrap(), None);
    records::mark_removed(&h.state.pool, h.event).await.unwrap();
    let again = make::automatic(&h.state, h.target, 90.0, true).await;
    assert_eq!(again.unwrap(), None, "removed stays removed");
    let me = h.user("ana").await;
    assert!(h.home(me).await.is_empty());
    let admin = view::list(&h.state.pool, me, true).await.unwrap();
    assert!(admin["events"].as_array().unwrap().is_empty());
}

/// Remove can be taken back for as long as the event is kept, not only
/// while its toast shows: administrators find it on the Events page, with
/// its badge as it was.
#[tokio::test]
async fn a_removed_event_is_offered_back_to_administrators_with_its_badge() {
    let h = Harness::new().await;
    let me = h.user("ana").await;
    let key = events::badge_key(&h.slug);
    sqlx::query("UPDATE badge SET name = 'Doomsday Premiere' WHERE rule = ?")
        .bind(&key)
        .execute(&h.state.pool)
        .await
        .unwrap();
    records::mark_removed(&h.state.pool, h.event).await.unwrap();

    let admin = view::list(&h.state.pool, me, true).await.unwrap();
    let removed = admin["removed"].as_array().unwrap();
    assert_eq!(removed.len(), 1, "{admin:?}");
    assert_eq!(removed[0]["slug"], serde_json::json!("doomsday"));
    let member = view::list(&h.state.pool, me, false).await.unwrap();
    assert!(member["removed"].as_array().unwrap().is_empty());

    // The worker's minute leaves the badge alone while the event is kept.
    sync::tick(&h.state).await.unwrap();
    records::restore(&h.state.pool, h.event).await.unwrap();
    let back = view::list(&h.state.pool, me, true).await.unwrap();
    assert_eq!(back["events"].as_array().unwrap().len(), 1);
    assert!(back["removed"].as_array().unwrap().is_empty());
    let (name,): (String,) = sqlx::query_as("SELECT name FROM badge WHERE rule = ?")
        .bind(&key)
        .fetch_one(&h.state.pool)
        .await
        .expect("the badge an administrator renamed is still there");
    assert_eq!(name, "Doomsday Premiere");
}

/// An award is worked out again from scratch during its first day. One
/// earned on opening night stays when the event is removed that day, and
/// a watch from after the removal earns nothing.
#[tokio::test]
async fn removing_an_event_takes_back_no_badge_and_gives_none_after() {
    let h = Harness::new().await;
    let zero = Utc::now() - Duration::days(2);
    h.opens(zero).await;
    let key = events::badge_key(&h.slug);

    let before = h.user("ben").await;
    h.watch(before, zero + Duration::hours(1), "tick").await;
    awards::run(&h.state, before, true).await.expect("run");
    assert!(h.held(before).await.contains(&key));

    records::mark_removed(&h.state.pool, h.event).await.unwrap();
    sqlx::query("UPDATE event SET removed_at = ? WHERE id = ?")
        .bind((zero + Duration::hours(2)).stamp())
        .bind(h.event)
        .execute(&h.state.pool)
        .await
        .unwrap();
    let after = h.user("dee").await;
    h.watch(after, zero + Duration::hours(3), "tick").await;
    for u in [before, after] {
        awards::run(&h.state, u, true).await.expect("run");
    }
    assert!(
        h.held(before).await.contains(&key),
        "earned before it was removed, and still in its first day"
    );
    assert!(
        !h.held(after).await.contains(&key),
        "a removed event gives nothing new"
    );
}

#[tokio::test]
async fn the_most_anticipated_leads_home() {
    let h = Harness::new().await;
    let me = h.user("ana").await;
    let other = seed(&h.state, "movie", 555_002, "Dune: Part Three").await;
    event(
        &h.state,
        other,
        "dune-part-three",
        "Dune: Part Three",
        300.0,
    )
    .await;
    let home = h.home(me).await;
    let names: Vec<&str> = home.iter().map(|e| e["name"].as_str().unwrap()).collect();
    assert_eq!(names, vec!["Dune: Part Three", "Doomsday"]);
}

#[tokio::test]
async fn a_film_stays_while_it_is_in_cinemas() {
    let h = Harness::new().await;
    let me = h.user("ana").await;
    h.opens(Utc::now() - Duration::days(20)).await;
    assert!(
        h.home(me).await.is_empty(),
        "a week after, not listed: gone"
    );
    records::set_listed(&h.state.pool, h.event, Some(50.0), true)
        .await
        .unwrap();
    let home = h.home(me).await;
    assert_eq!(home.len(), 1, "TMDB lists it in cinemas");
    assert_eq!(home[0]["phase"], "premiered");
}

#[tokio::test]
async fn home_shows_it_until_a_week_after() {
    let h = Harness::new().await;
    let me = h.user("ana").await;
    h.opens(Utc::now() + Duration::days(10)).await;
    let home = h.home(me).await;
    assert_eq!(home.len(), 1, "one event on Home");
    assert_eq!(home[0]["phase"], "live");
    assert_eq!(home[0]["name"], "Doomsday");
    assert!(
        home[0].get("readiness").is_none(),
        "no list to be ready for"
    );

    h.opens(Utc::now() - Duration::days(6)).await;
    assert_eq!(h.home(me).await[0]["phase"], "premiered");
    h.opens(Utc::now() - Duration::days(7) - Duration::hours(1))
        .await;
    assert!(h.home(me).await.is_empty());
}

#[tokio::test]
async fn hiding_takes_it_off_home_and_quiets_its_reminders() {
    let h = Harness::new().await;
    let shown = h.user("ana").await;
    let hider = h.user("ben").await;
    // A week to go, an hour ago: the week's reminder is due.
    h.opens(Utc::now() + Duration::days(7) - Duration::hours(1))
        .await;
    records::set_hidden(&h.state.pool, hider, h.event, true)
        .await
        .unwrap();

    assert!(h.home(hider).await.is_empty());
    let list = view::list(&h.state.pool, hider, false).await.unwrap();
    assert_eq!(
        list["events"][0]["hidden"], true,
        "still on Events, marked hidden"
    );

    sync::tell(&h.state, Utc::now()).await.unwrap();
    sync::tell(&h.state, Utc::now()).await.unwrap();
    let told = h.notices(shown).await;
    assert_eq!(told.len(), 1, "once, however often the worker runs");
    assert!(told[0].contains("A week to Doomsday"), "{told:?}");
    assert!(h.notices(hider).await.is_empty());

    records::set_hidden(&h.state.pool, hider, h.event, false)
        .await
        .unwrap();
    assert_eq!(h.home(hider).await.len(), 1);
}

#[tokio::test]
async fn the_confetti_is_marked_seen_once() {
    let h = Harness::new().await;
    let me = h.user("ana").await;
    assert!(records::mark_seen(&h.state.pool, me, h.event)
        .await
        .unwrap());
    assert!(!records::mark_seen(&h.state.pool, me, h.event)
        .await
        .unwrap());
    h.opens(Utc::now() - Duration::hours(1)).await;
    assert_eq!(h.home(me).await[0]["seen"], true);
}

#[tokio::test]
async fn off_hides_it_from_everyone_but_administrators() {
    let h = Harness::new().await;
    let me = h.user("ana").await;
    h.opens(Utc::now() + Duration::days(3)).await;
    records::set_state(&h.state.pool, h.event, false)
        .await
        .unwrap();
    assert!(h.home(me).await.is_empty());
    let mine = view::list(&h.state.pool, me, false).await.unwrap();
    assert!(mine["events"].as_array().unwrap().is_empty());
    let admin = view::list(&h.state.pool, me, true).await.unwrap();
    assert_eq!(admin["events"][0]["on"], false);
    assert_eq!(
        admin["events"][0]["badge"]["name"],
        "Opening Night: Doomsday"
    );
}

#[tokio::test]
async fn opening_night_only_for_a_watch_logged_then_and_it_outlives_the_event() {
    let h = Harness::new().await;
    let zero = Utc::now() - Duration::days(2);
    h.opens(zero).await;

    // The film itself, the evening it opened, ticked as it ended.
    let opening = h.user("ben").await;
    h.watch(opening, zero + Duration::hours(3), "tick").await;
    // The same evening, but marked with many others at once.
    let bulk = h.user("cy").await;
    h.watch(bulk, zero + Duration::hours(3), "bulk").await;

    for u in [opening, bulk] {
        awards::run(&h.state, u, true).await.expect("run");
    }
    let key = events::badge_key(&h.slug);
    assert!(h.held(opening).await.contains(&key));
    assert!(
        !h.held(bulk).await.contains(&key),
        "a bulk mark is no evening out"
    );

    // Over, and two days on, the worker takes the event away; the badge,
    // long past its first day, stays.
    sqlx::query("UPDATE badge_award SET awarded_at = ? WHERE user_id = ?")
        .bind((Utc::now() - Duration::days(4)).stamp())
        .bind(opening)
        .execute(&h.state.pool)
        .await
        .unwrap();
    h.opens(Utc::now() - Duration::days(8)).await;
    sync::tick(&h.state).await.unwrap();
    assert!(
        records::by_slug(&h.state.pool, &h.slug)
            .await
            .unwrap()
            .is_some(),
        "kept two days after it is over"
    );
    h.opens(Utc::now() - Duration::days(10)).await;
    sync::tick(&h.state).await.unwrap();
    assert!(records::by_slug(&h.state.pool, &h.slug)
        .await
        .unwrap()
        .is_none());
    awards::run(&h.state, opening, true).await.expect("run");
    assert!(h.held(opening).await.contains(&key), "kept for good");
    let (kept,): (bool,) = sqlx::query_as("SELECT EXISTS (SELECT 1 FROM badge WHERE rule = ?)")
        .bind(&key)
        .fetch_one(&h.state.pool)
        .await
        .unwrap();
    assert!(kept, "a badge someone holds stays");
}

#[tokio::test]
async fn a_badge_nobody_earned_goes_with_its_event() {
    let h = Harness::new().await;
    let key = events::badge_key(&h.slug);
    h.opens(Utc::now() - Duration::days(10)).await;
    sync::tick(&h.state).await.unwrap();
    let (kept,): (bool,) = sqlx::query_as("SELECT EXISTS (SELECT 1 FROM badge WHERE rule = ?)")
        .bind(&key)
        .fetch_one(&h.state.pool)
        .await
        .unwrap();
    assert!(!kept, "nobody holds it, nobody can earn it");
}
