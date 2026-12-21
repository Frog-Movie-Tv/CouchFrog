//! DEVELOPMENT ONLY. Which films would become events now, as the worker
//! decides (`events::auto`), against real TMDB.
//!
//!   cargo run --example events_check -- [scratch.db]
//!
//! Prints the films TMDB lists in cinemas and coming to them in
//! FROG_REGION, their popularity, which ones `pick` takes, and the day each
//! picked one opens here. Reads TMDB_API_KEY from .env; the scratch
//! database only keeps the TMDB cache, never point it at a real one.
use chrono::Utc;
use frog::events::{auto, make};
use frog::{catalog, config::Config, db, state::AppState};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let _ = dotenvy::dotenv();
    let path = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "events-check.db".into());
    let mut config = Config::from_env()?;
    config.database_url = format!("sqlite:{}?mode=rwc", path.replace('\\', "/"));
    let pool = db::connect(&config.database_url).await?;
    let state = AppState::new(pool, config);

    let playing = auto::now_playing(&state).await?;
    let coming = auto::coming(&state, Utc::now().date_naive()).await?;
    let picked = auto::pick(&playing, &coming);
    for (label, list) in [("In cinemas", &playing), ("Coming", &coming)] {
        println!("{label} ({}):", list.len());
        for l in list.iter().take(15) {
            let mark = if picked.iter().any(|p| p.tmdb_id == l.tmdb_id) {
                "*"
            } else {
                " "
            };
            println!(
                " {mark} {:>8.1}  {}  tmdb {}",
                l.popularity,
                l.day.map(|d| d.to_string()).unwrap_or_default(),
                l.tmdb_id
            );
        }
    }
    println!("Picked, with the day each opens here:");
    for l in picked {
        let id = catalog::ExternalId::tmdb("movie", l.tmdb_id);
        let (title_id, ..) = catalog::ensure(&state, &id).await?;
        let title = catalog::get_title(&state.pool, title_id).await?;
        let day = make::opening(&state, title_id, None).await?.day;
        println!("  {:>8.1}  {:?}  {}", l.popularity, day, title.name);
    }
    Ok(())
}
