//! DEVELOPMENT ONLY. What Frog answers for a comics search or a manga's
//! volumes, asked of the real routes against real Hardcover.
//!
//!   cargo run --example hardcover_check -- comics <name> [scratch.db]
//!   cargo run --example hardcover_check -- volumes <AniList manga id> [scratch.db]
//!
//! `comics` prints `/api/search/comics?q=<name>`: each card with its rank,
//! and the first one whole. `volumes` opens the manga from AniList (30002
//! is Berserk, 30656 Vagabond) and prints `/api/t/{id}/volumes`: each set
//! with its books, and the first book whole. Both ask again while the
//! answer says `pending`, as the page does.
//!
//! Reads HARDCOVER_TOKEN from .env and never prints it. The scratch
//! database keeps Hardcover's answers for a week, so a second run asks
//! nothing; never point it at a real one.
use std::time::Duration;

use axum::body::Body;
use axum::http::Request;
use frog::{config::Config, db, state::AppState};
use http_body_util::BodyExt;
use serde_json::Value;
use tower::ServiceExt;

async fn get(state: &AppState, path: &str) -> anyhow::Result<Value> {
    let req = Request::builder().uri(path).body(Body::empty())?;
    let res = frog::routes::router(state.clone()).oneshot(req).await?;
    let status = res.status();
    let bytes = res.into_body().collect().await?.to_bytes();
    let body: Value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
    anyhow::ensure!(status.is_success(), "{path} answered {status}: {body}");
    Ok(body)
}

/// The answer once it no longer says `pending`, asked at most eight times.
async fn settled(state: &AppState, path: &str) -> anyhow::Result<Value> {
    let mut body = get(state, path).await?;
    for _ in 0..8 {
        if body["pending"] != true {
            break;
        }
        tokio::time::sleep(Duration::from_secs(1)).await;
        body = get(state, path).await?;
    }
    Ok(body)
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let _ = dotenvy::dotenv();
    let usage = "usage: hardcover_check comics <name> | volumes <AniList manga id> [scratch.db]";
    let mut args = std::env::args().skip(1);
    let (what, which) = (args.next().expect(usage), args.next().expect(usage));
    let path = args.next().unwrap_or_else(|| "hardcover-check.db".into());

    let mut config = Config::from_env()?;
    config.database_url = format!("sqlite:{}?mode=rwc", path.replace('\\', "/"));
    anyhow::ensure!(
        config.books.hardcover.is_some(),
        "HARDCOVER_TOKEN is not set: both answers would be empty"
    );
    let pool = db::connect(&config.database_url).await?;
    let state = AppState::new(pool, config);

    match what.as_str() {
        "comics" => {
            let asked: String = which
                .bytes()
                .map(|b| match b {
                    b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' => (b as char).to_string(),
                    _ => format!("%{b:02X}"),
                })
                .collect();
            let body = settled(&state, &format!("/api/search/comics?q={asked}")).await?;
            let comics = body["comics"].as_array().cloned().unwrap_or_default();
            println!("pending {}, {} comics", body["pending"], comics.len());
            for c in &comics {
                println!(
                    "  {:>7}  {}  ({}) hardcover {}  {}",
                    c["rank"],
                    c["name"].as_str().unwrap_or("?"),
                    c["year"],
                    c["hardcover_id"],
                    c["series"]
                );
            }
            if let Some(first) = comics.first() {
                println!("{}", serde_json::to_string_pretty(first)?);
            }
        }
        "volumes" => {
            let opened = get(&state, &format!("/api/titles/anilist/{which}")).await?;
            let id = opened["item"]["id"]
                .as_i64()
                .ok_or_else(|| anyhow::anyhow!("the title has no id: {opened}"))?;
            println!("{} is /t/{id}", opened["item"]["name"]);
            let body = settled(&state, &format!("/api/t/{id}/volumes")).await?;
            let sets = body["sets"].as_array().cloned().unwrap_or_default();
            println!("pending {}, {} sets", body["pending"], sets.len());
            for set in &sets {
                let books = set["books"].as_array().cloned().unwrap_or_default();
                println!("  {} ({} books)", set["name"], books.len());
                for b in &books {
                    println!(
                        "    {:>5}  {}  ({}) hardcover {}",
                        b["position"],
                        b["name"].as_str().unwrap_or("?"),
                        b["year"],
                        b["hardcover_id"]
                    );
                }
            }
            if let Some(first) = sets.first().and_then(|s| s["books"].get(0)) {
                println!("{}", serde_json::to_string_pretty(first)?);
            }
        }
        _ => anyhow::bail!(usage),
    }
    Ok(())
}
