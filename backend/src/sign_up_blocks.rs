//! Where new accounts may not come from: email domains and network
//! addresses an administrator refuses, on top of `signup`'s own list of
//! throwaway ones.
//!
//! Only a new sign-up is refused, and for a domain a member's change to an
//! address there. Nobody already here loses anything: a household, a school
//! and a phone network each share one address.

use std::net::IpAddr;

use chrono::Utc;
use serde::{Deserialize, Serialize};
use sqlx::SqlitePool;

use crate::clock::Stamp;
use crate::error::{AppError, AppResult};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Domain,
    Address,
}

impl Kind {
    fn as_db(self) -> &'static str {
        match self {
            Kind::Domain => "domain",
            Kind::Address => "address",
        }
    }
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct Block {
    pub id: i64,
    pub kind: String,
    pub value: String,
    pub created_at: String,
}

/// A network address as it is kept and compared. An IPv6 connection is given
/// a whole /64 and moves about in it, so that is what is kept of one.
fn network(address: IpAddr) -> String {
    match address.to_canonical() {
        IpAddr::V4(v4) => v4.to_string(),
        IpAddr::V6(v6) => {
            let s = v6.segments();
            format!("{:x}:{:x}:{:x}:{:x}::/64", s[0], s[1], s[2], s[3])
        }
    }
}

/// What was typed, as it is kept: a domain ("@spam.example" is one too), or a
/// network address.
pub fn read(typed: &str) -> AppResult<(Kind, String)> {
    let typed = typed.trim().to_ascii_lowercase();
    if let Ok(address) = typed.trim_end_matches("/64").parse::<IpAddr>() {
        return Ok((Kind::Address, network(address)));
    }
    let domain = typed.rsplit('@').next().unwrap_or_default();
    let labels: Vec<&str> = domain.split('.').collect();
    let sound = domain.len() <= 253
        && labels.len() >= 2
        && labels.iter().all(|l| {
            !l.is_empty()
                && l.len() <= 63
                && l.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
        })
        && labels
            .last()
            .is_some_and(|tld| tld.len() >= 2 && tld.chars().any(|c| c.is_ascii_alphabetic()));
    if !sound {
        return Err(AppError::BadRequest(
            "Type an email domain, such as example.com, or a network address.".into(),
        ));
    }
    Ok((Kind::Domain, domain.to_string()))
}

/// Every block, newest first.
pub async fn all(pool: &SqlitePool) -> AppResult<Vec<Block>> {
    Ok(
        sqlx::query_as("SELECT id, kind, value, created_at FROM sign_up_block ORDER BY id DESC")
            .fetch_all(pool)
            .await?,
    )
}

/// Refuse sign-ups from what was typed. Adding one that is there changes
/// nothing.
pub async fn add(pool: &SqlitePool, typed: &str) -> AppResult<Block> {
    let (kind, value) = read(typed)?;
    sqlx::query(
        "INSERT INTO sign_up_block (kind, value, created_at) VALUES (?, ?, ?)
         ON CONFLICT (kind, value) DO NOTHING",
    )
    .bind(kind.as_db())
    .bind(&value)
    .bind(Utc::now().stamp())
    .execute(pool)
    .await?;
    Ok(sqlx::query_as(
        "SELECT id, kind, value, created_at FROM sign_up_block WHERE kind = ? AND value = ?",
    )
    .bind(kind.as_db())
    .bind(&value)
    .fetch_one(pool)
    .await?)
}

/// Let it in again. What it was, when there was one.
pub async fn remove(pool: &SqlitePool, id: i64) -> AppResult<Option<String>> {
    let row: Option<(String,)> =
        sqlx::query_as("DELETE FROM sign_up_block WHERE id = ? RETURNING value")
            .bind(id)
            .fetch_optional(pool)
            .await?;
    Ok(row.map(|(value,)| value))
}

/// Refuses an email address at a blocked domain, or anything under one.
/// `email` has been through `signup::check_email`.
pub async fn check_domain(pool: &SqlitePool, email: &str) -> AppResult<()> {
    let domain = email.rsplit('@').next().unwrap_or_default().to_string();
    let (blocked,): (bool,) = sqlx::query_as(
        "SELECT EXISTS (SELECT 1 FROM sign_up_block
                         WHERE kind = 'domain' AND (?1 = value OR ?1 LIKE '%.' || value))",
    )
    .bind(domain)
    .fetch_one(pool)
    .await?;
    if blocked {
        return Err(AppError::BadRequest(
            "Addresses at that domain cannot be used here. Try another.".into(),
        ));
    }
    Ok(())
}

/// Refuses a new account from a blocked network address. `client` is
/// `auth::client_key`'s; one that is no address passes.
pub async fn check_address(pool: &SqlitePool, client: &str) -> AppResult<()> {
    let Ok(address) = client.parse::<IpAddr>() else {
        return Ok(());
    };
    let (blocked,): (bool,) = sqlx::query_as(
        "SELECT EXISTS (SELECT 1 FROM sign_up_block WHERE kind = 'address' AND value = ?)",
    )
    .bind(network(address))
    .fetch_one(pool)
    .await?;
    if blocked {
        return Err(AppError::Forbidden(
            "New accounts cannot be made from this network.".into(),
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_domain_or_an_address_is_told_apart() {
        for (typed, kind, value) in [
            ("Spam.Example", Kind::Domain, "spam.example"),
            ("@spam.example", Kind::Domain, "spam.example"),
            ("someone@spam.example", Kind::Domain, "spam.example"),
            (" 203.0.113.9 ", Kind::Address, "203.0.113.9"),
            ("::ffff:203.0.113.9", Kind::Address, "203.0.113.9"),
            ("2001:db8:1:2:aaaa::1", Kind::Address, "2001:db8:1:2::/64"),
            ("2001:db8:1:2::/64", Kind::Address, "2001:db8:1:2::/64"),
        ] {
            assert_eq!(read(typed).unwrap(), (kind, value.to_string()), "{typed}");
        }
        for typed in ["", "example", "exa mple.com", "300.1.1.1", ".com", "a..b"] {
            assert!(read(typed).is_err(), "{typed}");
        }
    }
}
