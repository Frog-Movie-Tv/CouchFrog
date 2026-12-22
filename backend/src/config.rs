use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::atomic::AtomicI64;
use std::sync::Arc;

/// Everything the process needs from the environment, read once at startup.
#[derive(Clone, Debug)]
pub struct Config {
    pub tmdb_api_key: String,
    pub database_url: String,
    pub bind: SocketAddr,
    pub static_dir: PathBuf,
    pub region: String,
    pub language: String,
    pub admin_username: Option<String>,
    pub admin_password: Option<String>,
    pub secure_cookies: bool,
    pub session_days: i64,
    /// AniList API client. All three are needed, or AniList stays hidden.
    pub anilist: Option<AniListClient>,
    /// MDBList, for IMDb, Rotten Tomatoes and Metacritic scores. Without a
    /// key those simply do not appear.
    pub mdblist: Option<MdbListClient>,
    /// Metron, for comics (`METRON_API_KEY`, free with an account).
    /// Without a key there are no comics.
    pub metron: Option<MetronClient>,
    /// TVmaze's public API, for the moment an episode airs. It needs no key.
    /// Only tests point this elsewhere.
    pub tvmaze_url: String,
    /// Where Frog's releases are published, for the signed Firefox build of
    /// the browser extension that Settings installs from here. Only tests and
    /// forks point this elsewhere.
    pub extension_releases: String,
    /// Where books and the films made from them come from. None needs a key.
    pub books: BookSources,
    /// Cloudflare Turnstile on sign-up and sign-in. Free; without both keys
    /// nothing is asked.
    pub turnstile: Option<Turnstile>,
}

/// A site key (public: the browser renders the check with it) and its
/// secret, which stays here and checks the browser's answer.
#[derive(Clone)]
pub struct Turnstile {
    pub site_key: String,
    pub secret: String,
    /// Only tests point this elsewhere.
    pub verify_url: String,
}

impl std::fmt::Debug for Turnstile {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Turnstile")
            .field("site_key", &self.site_key)
            .finish_non_exhaustive()
    }
}

/// Open Library for books and their covers, Wikidata for which film or show
/// was made from which book. Public, free and keyless; only tests point
/// them elsewhere.
#[derive(Clone, Debug)]
pub struct BookSources {
    pub openlibrary_url: String,
    pub covers_url: String,
    pub wikidata_url: String,
    /// Wikipedia's API, for which chapters a manga's volumes hold.
    pub wikipedia_url: String,
    /// An address Open Library and Wikidata may write to about this Frog's
    /// requests (`FROG_CONTACT`). Open Library lets a caller that names one
    /// ask three times as often. Optional: without it Frog asks once a second.
    pub contact: Option<String>,
    /// Hardcover, asked before Open Library when its free key is set
    /// (`HARDCOVER_TOKEN`). Without it books come from Open Library alone.
    pub hardcover: Option<Hardcover>,
}

impl BookSources {
    fn from_env() -> Self {
        Self {
            openlibrary_url: env_or("OPENLIBRARY_API_URL", "https://openlibrary.org"),
            covers_url: env_or("OPENLIBRARY_COVERS_URL", "https://covers.openlibrary.org"),
            wikidata_url: env_or("WIKIDATA_SPARQL_URL", "https://query.wikidata.org/sparql"),
            wikipedia_url: env_or("WIKIPEDIA_API_URL", "https://en.wikipedia.org/w/api.php"),
            contact: env_opt("FROG_CONTACT"),
            hardcover: Hardcover::from_env(),
        }
    }

    /// Nowhere at all, for tests that must never reach a real site.
    pub fn offline() -> Self {
        Self {
            openlibrary_url: "http://127.0.0.1:9".into(),
            covers_url: "http://127.0.0.1:9".into(),
            wikidata_url: "http://127.0.0.1:9".into(),
            wikipedia_url: "http://127.0.0.1:9".into(),
            contact: None,
            hardcover: None,
        }
    }
}

/// A personal key from a Hardcover account (Settings, Hardcover API), free.
/// Sent as a header, so it is in no address and no log.
#[derive(Clone)]
pub struct Hardcover {
    pub token: String,
    /// Its GraphQL endpoint; only tests point it elsewhere.
    pub api_url: String,
    /// Where its covers are served from.
    pub assets_url: String,
}

impl Hardcover {
    fn from_env() -> Option<Self> {
        // Hardcover shows the key with "Bearer " in front; either is taken.
        let token = env_opt("HARDCOVER_TOKEN")?;
        let token = token
            .strip_prefix("Bearer ")
            .unwrap_or(&token)
            .trim()
            .to_string();
        (!token.is_empty()).then(|| Self {
            token,
            api_url: env_or("HARDCOVER_API_URL", "https://api.hardcover.app/v1/graphql"),
            assets_url: env_or("HARDCOVER_ASSETS_URL", "https://assets.hardcover.app"),
        })
    }
}

impl std::fmt::Debug for Hardcover {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Hardcover")
            .field("api_url", &self.api_url)
            .finish_non_exhaustive()
    }
}

/// A personal key from a Metron account (metron.cloud), sent as a Bearer
/// token, so it is in no address and no log.
#[derive(Clone)]
pub struct MetronClient {
    pub token: String,
    /// Its API, `…/api`; only tests point it elsewhere.
    pub api_url: String,
}

/// Never the key: a config dump must not carry it.
impl std::fmt::Debug for MetronClient {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MetronClient")
            .field("api_url", &self.api_url)
            .finish_non_exhaustive()
    }
}

/// A free key from mdblist.com/preferences. It stays on the server: only
/// `ratings` reads it, and no answer or log carries it.
#[derive(Clone)]
pub struct MdbListClient {
    pub key: String,
    /// Only tests point this elsewhere.
    pub api_url: String,
    pub budget: Arc<Budget>,
}

/// Requests left today, as MDBList last said, and when that resets. Kept in
/// memory: a restart forgets it, and the next answer says it again.
#[derive(Debug)]
pub struct Budget {
    pub remaining: AtomicI64,
    pub resets_at: AtomicI64,
}

impl Default for Budget {
    fn default() -> Self {
        Self {
            remaining: AtomicI64::new(i64::MAX),
            resets_at: AtomicI64::new(0),
        }
    }
}

impl std::fmt::Debug for MdbListClient {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MdbListClient")
            .field("api_url", &self.api_url)
            .finish_non_exhaustive()
    }
}

/// An application registered at anilist.co/settings/developer. Its redirect
/// URL is fixed there, so one client serves exactly one public address.
#[derive(Clone, Debug)]
pub struct AniListClient {
    pub id: String,
    pub secret: String,
    pub redirect_uri: String,
    /// GraphQL endpoint and sign-in site. Only tests point these elsewhere.
    pub api_url: String,
    pub site_url: String,
    /// The Anime-IDs list that says which TVDB/IMDb entry each AniList id is.
    pub anime_ids_url: String,
    /// Fribb's anime-lists, which says which TMDB entry (and TMDB season)
    /// each AniList id is.
    pub anime_lists_url: String,
}

/// The community lists that say which TMDB entry each AniList id is.
pub const ANIME_IDS_URL: &str =
    "https://raw.githubusercontent.com/Kometa-Team/Anime-IDs/master/anime_ids.json";
pub const ANIME_LISTS_URL: &str =
    "https://raw.githubusercontent.com/Fribb/anime-lists/master/anime-list-full.json";

fn env_opt(key: &str) -> Option<String> {
    match std::env::var(key) {
        Ok(v) if !v.trim().is_empty() => Some(v.trim().to_string()),
        _ => None,
    }
}

fn env_or(key: &str, default: &str) -> String {
    env_opt(key).unwrap_or_else(|| default.to_string())
}

impl Config {
    pub fn from_env() -> anyhow::Result<Self> {
        let bind: SocketAddr = env_or("FROG_BIND", "0.0.0.0:8080")
            .parse()
            .map_err(|e| anyhow::anyhow!("FROG_BIND is not a valid socket address: {e}"))?;

        Ok(Self {
            // Missing key is not fatal: the app still boots so you can reach the
            // settings screen and see a clear message instead of a dead container.
            tmdb_api_key: env_or("TMDB_API_KEY", ""),
            database_url: env_or("DATABASE_URL", "sqlite:./data/frog.db?mode=rwc"),
            bind,
            static_dir: PathBuf::from(env_or("FROG_STATIC_DIR", "./static")),
            region: env_or("FROG_REGION", "BE"),
            language: env_or("FROG_LANGUAGE", "en-US"),
            admin_username: env_opt("FROG_ADMIN_USERNAME"),
            admin_password: env_opt("FROG_ADMIN_PASSWORD"),
            secure_cookies: matches!(env_or("FROG_SECURE_COOKIES", "0").as_str(), "1" | "true"),
            session_days: env_or("FROG_SESSION_DAYS", "90").parse().unwrap_or(90),
            anilist: match (
                env_opt("ANILIST_CLIENT_ID"),
                env_opt("ANILIST_CLIENT_SECRET"),
                env_opt("ANILIST_REDIRECT_URI"),
            ) {
                (Some(id), Some(secret), Some(redirect_uri)) => Some(AniListClient {
                    id,
                    secret,
                    redirect_uri,
                    api_url: env_or("ANILIST_API_URL", "https://graphql.anilist.co"),
                    site_url: env_or("ANILIST_SITE_URL", "https://anilist.co"),
                    anime_ids_url: env_or("ANIME_IDS_URL", ANIME_IDS_URL),
                    anime_lists_url: env_or("ANIME_LISTS_URL", ANIME_LISTS_URL),
                }),
                _ => None,
            },
            mdblist: env_opt("MDBLIST_API_KEY").map(|key| MdbListClient {
                key,
                api_url: env_or("MDBLIST_API_URL", "https://api.mdblist.com"),
                budget: Arc::default(),
            }),
            metron: env_opt("METRON_API_KEY")
                .map(|token| {
                    token
                        .strip_prefix("Bearer ")
                        .unwrap_or(&token)
                        .trim()
                        .to_string()
                })
                .filter(|token| !token.is_empty())
                .map(|token| MetronClient {
                    token,
                    api_url: env_or("METRON_API_URL", "https://metron.cloud/api"),
                }),
            tvmaze_url: env_or("TVMAZE_API_URL", "https://api.tvmaze.com"),
            extension_releases: env_or(
                "FROG_EXTENSION_RELEASES",
                concat!(env!("BRAND_REPOSITORY"), "/releases"),
            ),
            books: BookSources::from_env(),
            turnstile: match (env_opt("TURNSTILE_SITE_KEY"), env_opt("TURNSTILE_SECRET")) {
                (Some(site_key), Some(secret)) => Some(Turnstile {
                    site_key,
                    secret,
                    verify_url: env_or(
                        "TURNSTILE_VERIFY_URL",
                        "https://challenges.cloudflare.com/turnstile/v0/siteverify",
                    ),
                }),
                _ => None,
            },
        })
    }

    pub fn has_tmdb_key(&self) -> bool {
        !self.tmdb_api_key.is_empty()
    }
}
