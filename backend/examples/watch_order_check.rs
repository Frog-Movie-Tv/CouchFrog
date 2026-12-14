//! DEVELOPMENT ONLY. A title's watch order as Frog would work it out,
//! against real TMDB, AniList and Wikidata.
//!
//!   cargo run --example watch_order_check -- <movie|tv|anilist> <id> [--record <case>] [scratch.db]
//!
//! `--record` also writes what the providers said to
//! `tests/fixtures/watch_order/<case>.json`, which `tests/watch_order.rs`
//! decides again on every run.
//!
//! Reads TMDB_API_KEY from .env. The scratch database keeps the anime map and
//! the caches between runs; never point it at a real one.
use frog::watch_order::{decide, gather};
use frog::{anilist, catalog, config::Config, db, routes, state::AppState};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let _ = dotenvy::dotenv();
    // What the walks log (a provider not answering, a limit reached).
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::new("frog=info"))
        .with_target(false)
        .init();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let usage = "usage: watch_order_check <movie|tv|anilist> <id> [--record <case>] [scratch.db]";
    let kind = args.first().expect(usage).clone();
    let id: i64 = args.get(1).expect(usage).parse()?;
    let mut record: Option<String> = None;
    let mut path = "watch-order-check.db".to_string();
    let mut rest = args.iter().skip(2);
    while let Some(a) = rest.next() {
        if a == "--record" {
            record = rest.next().cloned();
        } else {
            path = a.clone();
        }
    }

    let mut config = Config::from_env()?;
    config.database_url = format!("sqlite:{}?mode=rwc", path.replace('\\', "/"));
    let pool = db::connect(&config.database_url).await?;
    let state = AppState::new(pool, config);
    let api = anilist::Api::public(&state);
    anilist::ensure_map(&state, api.client).await?;

    let (title_id, _) = routes::titles::by_address(&state, &kind, id).await?;
    let row = catalog::get_title(&state.pool, title_id).await?;
    println!("{} ({})", row.name, row.kind);
    let gathered = gather::gather(&state, title_id).await?;
    let outcome = decide::decide(&gathered);
    println!(
        "reason: {:?}{}",
        outcome.reason,
        if outcome.capped { ", capped" } else { "" }
    );
    if let Some(f) = &outcome.franchise {
        println!("{} ({:?}, {:?})", f.name, f.shape, f.origin);
        for e in &f.entries {
            println!(
                "  {:>3} {:<10} {:<8} {} {}",
                e.release,
                e.date.as_deref().unwrap_or("?"),
                format!("{:?}", e.role),
                e.name,
                e.note.as_deref().unwrap_or("")
            );
        }
        let seed = gathered.seed.tmdb.clone();
        if let Some(here) = f.entries.iter().position(|e| e.tmdb_key() == seed) {
            if f.shape == frog::watch_order::Shape::Universe {
                let t = decide::thread(&f.entries, here);
                let names = |list: &[usize]| {
                    list.iter()
                        .map(|&i| f.entries[i].name.as_str())
                        .collect::<Vec<_>>()
                        .join(", ")
                };
                println!("thread: watch first {}", names(&t.watch_first));
                println!(
                    "thread: continues in {}{}",
                    names(&t.continues_in),
                    if t.nearest { " (neighbours)" } else { "" }
                );
            }
        }
        for s in &f.source_material {
            println!("  source: {} ({}, {:?})", s.name, s.form, s.year);
        }
    }
    for r in &outcome.related {
        println!("related: {:?} {} ({:?})", r.relation, r.name, r.date);
    }
    if let Some(case) = record {
        let dir =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/watch_order");
        std::fs::create_dir_all(&dir)?;
        let file = dir.join(format!("{case}.json"));
        std::fs::write(&file, serde_json::to_string_pretty(&gathered)? + "\n")?;
        println!("recorded {}", file.display());
    }
    Ok(())
}
