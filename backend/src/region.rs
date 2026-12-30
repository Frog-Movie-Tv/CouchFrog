//! Where someone is, for what differs by country on a title's page: where
//! to watch it and its age rating. What they chose in Settings → Watching,
//! else the country the request came from (Cloudflare's `CF-IPCountry`),
//! else the instance's own (`FROG_REGION`). Nothing here is kept but the
//! choice. What the worker gathers for everyone (Airing's films, events)
//! stays the instance's.

use axum::http::HeaderMap;
use sqlx::SqlitePool;

use crate::clock::Stamp;
use crate::error::AppResult;
use crate::state::AppState;

/// `app_setting` key holding the country an account chose ("FR").
pub const KEY: &str = "region";

/// A country as TMDB names one: two letters, capitals.
pub fn code(text: &str) -> Option<String> {
    let text = text.trim();
    (text.len() == 2 && text.bytes().all(|b| b.is_ascii_alphabetic()))
        .then(|| text.to_ascii_uppercase())
}

/// The country a request came from, when Cloudflare says one. `XX` is its
/// word for unknown; `T1` (Tor) is no country and fails `code`.
pub fn seen(headers: &HeaderMap) -> Option<String> {
    headers
        .get("cf-ipcountry")
        .and_then(|v| v.to_str().ok())
        .and_then(code)
        .filter(|c| c != "XX")
}

/// Chosen, else where the request came from, else the instance's. Pure.
pub fn pick(chosen: Option<String>, seen: Option<String>, own: &str) -> String {
    chosen.or(seen).unwrap_or_else(|| own.to_string())
}

/// The country an account chose, if it chose one.
pub async fn chosen(pool: &SqlitePool, user_id: i64) -> Option<String> {
    if user_id == crate::auth::NOBODY {
        return None;
    }
    let raw: Option<(String,)> =
        sqlx::query_as("SELECT value FROM app_setting WHERE user_id = ? AND key = ?")
            .bind(user_id)
            .bind(KEY)
            .fetch_optional(pool)
            .await
            .ok()
            .flatten();
    raw.and_then(|(r,)| code(&r))
}

/// Keep an account's choice; anything that is no country goes back to
/// following where they are.
pub async fn choose(pool: &SqlitePool, user_id: i64, region: &str) -> AppResult<()> {
    let Some(region) = code(region) else {
        sqlx::query("DELETE FROM app_setting WHERE user_id = ? AND key = ?")
            .bind(user_id)
            .bind(KEY)
            .execute(pool)
            .await?;
        return Ok(());
    };
    sqlx::query(
        "INSERT INTO app_setting (user_id, key, value, updated_at) VALUES (?, ?, ?, ?)
         ON CONFLICT (user_id, key) DO UPDATE SET
            value = excluded.value,
            updated_at = excluded.updated_at",
    )
    .bind(user_id)
    .bind(KEY)
    .bind(region)
    .bind(chrono::Utc::now().stamp())
    .execute(pool)
    .await?;
    Ok(())
}

/// The country to answer this request for.
pub async fn of(state: &AppState, user_id: i64, headers: &HeaderMap) -> String {
    pick(
        chosen(&state.pool, user_id).await,
        seen(headers),
        state.tmdb.region(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn from(country: &str) -> HeaderMap {
        let mut headers = HeaderMap::new();
        headers.insert("cf-ipcountry", country.parse().unwrap());
        headers
    }

    #[test]
    fn a_choice_wins_then_where_the_request_came_from_then_the_instance() {
        let be = seen(&from("be"));
        assert_eq!(be.as_deref(), Some("BE"));
        assert_eq!(pick(Some("FR".into()), be.clone(), "US"), "FR");
        assert_eq!(pick(None, be, "US"), "BE");
        assert_eq!(pick(None, None, "US"), "US");
    }

    #[test]
    fn only_a_country_counts() {
        assert_eq!(seen(&from("XX")), None, "Cloudflare's unknown");
        assert_eq!(seen(&from("T1")), None, "Tor is no country");
        assert_eq!(seen(&HeaderMap::new()), None);
        assert_eq!(code(" fr "), Some("FR".into()));
        assert_eq!(code("FRA"), None);
        assert_eq!(code(""), None);
    }
}
