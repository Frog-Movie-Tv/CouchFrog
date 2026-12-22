//! Where a request's time goes. Every call to a provider (TMDB, AniList,
//! Open Library, TVmaze, Wikidata, Hardcover, Metron, MDBList) goes through
//! `track`, which logs how long it took and adds it to the request being
//! answered, if there is one. `server_timing` writes that onto the answer
//! as a `Server-Timing` header, so a browser's network panel shows the
//! split between Frog itself and each provider without a profiler.

use std::future::Future;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use axum::http::HeaderValue;

/// A provider call slower than this is logged at info, the rest at debug.
const SLOW: Duration = Duration::from_millis(1000);

type Spent = Arc<Mutex<Vec<(&'static str, Duration)>>>;

tokio::task_local! {
    static SPENT: Spent;
}

/// Time one provider call. Calls made from the worker, or from a task
/// spawned off the request, are logged but belong to no answer.
pub async fn track<F: Future>(provider: &'static str, call: F) -> F::Output {
    let started = Instant::now();
    let out = call.await;
    let took = started.elapsed();
    if took >= SLOW {
        tracing::info!(provider, ms = took.as_millis() as u64, "slow provider call");
    } else {
        tracing::debug!(provider, ms = took.as_millis() as u64, "provider call");
    }
    let _ = SPENT.try_with(|spent| {
        if let Ok(mut list) = spent.lock() {
            list.push((provider, took));
        }
    });
    out
}

/// `request.timed("tmdb")` in place of `request.send()`.
pub trait Timed {
    fn timed(
        self,
        provider: &'static str,
    ) -> impl Future<Output = reqwest::Result<reqwest::Response>> + Send;
}

impl Timed for reqwest::RequestBuilder {
    fn timed(
        self,
        provider: &'static str,
    ) -> impl Future<Output = reqwest::Result<reqwest::Response>> + Send {
        track(provider, self.send())
    }
}

/// The header's value: the whole answer as `app`, then each provider with
/// its total and how many calls, in the order first called.
pub fn header(total: Duration, spent: &[(&'static str, Duration)]) -> String {
    let ms = |d: Duration| d.as_secs_f64() * 1000.0;
    let mut parts = vec![format!("app;dur={:.1}", ms(total))];
    let mut seen: Vec<(&'static str, Duration, usize)> = Vec::new();
    for (provider, took) in spent {
        match seen.iter_mut().find(|(p, _, _)| p == provider) {
            Some(entry) => {
                entry.1 += *took;
                entry.2 += 1;
            }
            None => seen.push((provider, *took, 1)),
        }
    }
    for (provider, took, calls) in seen {
        parts.push(format!(
            "{provider};dur={:.1};desc=\"{calls} call{}\"",
            ms(took),
            if calls == 1 { "" } else { "s" }
        ));
    }
    parts.join(", ")
}

/// Middleware: time the answer and every provider call made for it.
pub async fn server_timing(
    req: axum::extract::Request,
    next: axum::middleware::Next,
) -> axum::response::Response {
    let started = Instant::now();
    let spent: Spent = Arc::default();
    let mut res = SPENT.scope(spent.clone(), next.run(req)).await;
    let list = spent.lock().map(|l| l.clone()).unwrap_or_default();
    if let Ok(value) = HeaderValue::from_str(&header(started.elapsed(), &list)) {
        res.headers_mut().insert("server-timing", value);
    }
    res
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn providers_add_up_in_the_order_first_called() {
        let ms = Duration::from_millis;
        let h = header(
            ms(250),
            &[("tmdb", ms(100)), ("anilist", ms(40)), ("tmdb", ms(50))],
        );
        assert_eq!(
            h,
            "app;dur=250.0, tmdb;dur=150.0;desc=\"2 calls\", anilist;dur=40.0;desc=\"1 call\""
        );
    }

    #[tokio::test]
    async fn a_call_counts_toward_the_answer_it_was_made_for() {
        let spent: Spent = Arc::default();
        SPENT
            .scope(spent.clone(), async {
                track("tmdb", async {}).await;
            })
            .await;
        assert_eq!(spent.lock().unwrap().len(), 1);
        // Outside any answer it is only logged.
        track("tmdb", async {}).await;
    }
}
