use sqlx::SqlitePool;
use std::sync::Arc;

use crate::config::Config;
use crate::throttle::Throttle;
use crate::tmdb::Tmdb;

#[derive(Clone)]
pub struct AppState {
    pub pool: SqlitePool,
    pub tmdb: Tmdb,
    pub config: Arc<Config>,
    /// Recent failed sign-ins: one key per account and one per caller address,
    /// so hammering one account cannot lock out the others and a single address
    /// cannot hammer them all.
    pub login_failures: Arc<Throttle>,
    /// Tries of a reset link, one key per caller address.
    pub reset_failures: Arc<Throttle>,
    /// Wrong browser extension tokens, one key per caller address.
    pub token_failures: Arc<Throttle>,
    /// New accounts, one key per caller address.
    pub sign_ups: Arc<Throttle>,
    /// Requests from people who are not signed in, one key per address.
    pub visitors: Arc<Throttle>,
    pub pictures: Arc<Throttle>,
    /// Confirmation emails asked for, one key per account.
    pub emails: Arc<Throttle>,
    /// The mail relay, when the server has one (`mail.rs`). Set by `main`.
    pub mail: Option<Arc<crate::mail::Mail>>,
    /// The browser extension's Firefox build, and the links Settings gives out to it.
    pub addon: Arc<crate::addon::Addon>,
    /// Held while a name is checked and written. The column is only unique as
    /// typed, so "Mihai" and "mihai" arriving together would both pass the
    /// check; one process means this one lock is enough, with no migration that
    /// could refuse a database already holding such a pair.
    pub names: Arc<tokio::sync::Mutex<()>>,
    /// For everything that is not TMDB: push services, TVmaze.
    pub http: reqwest::Client,
    /// Titles whose adaptations are being looked up, so two visits at once
    /// never ask Wikidata and AniList twice.
    pub looking_up: Arc<std::sync::Mutex<std::collections::HashSet<i64>>>,
    /// Titles whose watch order a page is having worked out right now, in a
    /// task of their own rather than behind the worker's queue.
    pub ordering: Arc<std::sync::Mutex<std::collections::HashSet<i64>>>,
    /// Accounts with an AniList sync running, so two never overlap. Kept
    /// here rather than in a static: an account's id is only unique within
    /// one database, and the tests run many databases in one process.
    pub anilist_syncing: Arc<std::sync::Mutex<std::collections::HashSet<i64>>>,
    /// The words kept books are found by, which a misspelt book search is
    /// put right with (`openlibrary::index::spelled`).
    pub book_words: Arc<crate::openlibrary::index::Words>,
    /// The best known names, which a search nothing answers is put right by.
    pub known_names: Arc<crate::spelling::Names>,
    /// Set while a search's books are being asked about their series, so
    /// two searches a second apart never ask about the same books.
    pub series_looking: Arc<std::sync::atomic::AtomicBool>,
    /// Manga whose volumes are being read from Wikipedia (`wikipedia`).
    pub volume_lists: Arc<crate::wikipedia::Lookups>,
    /// The status page's picture of the services Frog reads from, kept by
    /// the worker and read by `/status.json`.
    pub uptime: Arc<crate::uptime::Board>,
    /// A visitor's front page and Airing as last written (`prerender`).
    pub pages: Arc<crate::prerender::Kept>,
    /// The sitemap as last written (`seo::prepare_sitemap`).
    pub sitemap: Arc<tokio::sync::Mutex<Option<axum::body::Bytes>>>,
}

impl AppState {
    pub fn new(pool: SqlitePool, config: Config) -> Self {
        let tmdb = Tmdb::new(
            pool.clone(),
            config.tmdb_api_key.clone(),
            config.language.clone(),
            config.region.clone(),
        );
        Self {
            pool,
            tmdb,
            config: Arc::new(config),
            login_failures: Arc::new(Throttle::for_sign_in()),
            reset_failures: Arc::new(Throttle::for_resets()),
            token_failures: Arc::new(Throttle::for_tokens()),
            sign_ups: Arc::new(Throttle::for_sign_ups()),
            visitors: Arc::new(Throttle::for_visitors()),
            pictures: Arc::new(Throttle::for_pictures()),
            emails: Arc::new(Throttle::for_emails()),
            mail: None,
            addon: Arc::new(crate::addon::Addon::default()),
            names: Arc::new(tokio::sync::Mutex::new(())),
            looking_up: Arc::default(),
            ordering: Arc::default(),
            anilist_syncing: Arc::default(),
            book_words: Arc::default(),
            known_names: Arc::default(),
            series_looking: Arc::default(),
            volume_lists: Arc::default(),
            http: reqwest::Client::builder()
                .timeout(std::time::Duration::from_secs(15))
                .user_agent(crate::brand::USER_AGENT)
                .build()
                .unwrap_or_default(),
            uptime: Arc::new(crate::uptime::Board::default()),
            pages: Arc::default(),
            sitemap: Arc::default(),
        }
    }
}
