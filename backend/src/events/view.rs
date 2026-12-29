//! An event as one account sees it: the hero on Home, the Events list and
//! an event's own page. Everything here is read for the account asking;
//! other people appear only through `store::shown_to`.

use chrono::{DateTime, Duration, NaiveDate, Utc};
use serde_json::{json, Value};
use sqlx::SqlitePool;
use std::collections::HashSet;

use super::records::{self, EventRow};
use super::{phase, zero, Phase, SHOWS_FROM_DAYS};
use crate::catalog::{self, TitleRow};
use crate::clock::Stamp;
use crate::error::AppResult;
use crate::palette::Palette;
use crate::store::{self, ItemFacts};

/// An event whose title is Frog's and whose day is known.
pub struct Known {
    pub row: EventRow,
    pub day: NaiveDate,
    pub title_id: i64,
}

/// Every event ready to show. Off ones only for administrators.
pub async fn known(pool: &SqlitePool, with_off: bool) -> AppResult<Vec<Known>> {
    let mut out = Vec::new();
    for row in records::all(pool).await? {
        let (Some(title_id), Some(day)) = (row.title_id, row.day()) else {
            continue;
        };
        if row.removed || (!with_off && !row.on()) {
            continue;
        }
        out.push(Known { row, day, title_id });
    }
    Ok(out)
}

/// Every event a badge can still rest on: those switched on, and with
/// them the ones an administrator took away, which give nothing new but
/// keep what was earned before (`EventRow::counts_until`).
pub async fn earning(pool: &SqlitePool) -> AppResult<Vec<Known>> {
    let mut out = Vec::new();
    for row in records::all(pool).await? {
        let (Some(title_id), Some(day)) = (row.title_id, row.day()) else {
            continue;
        };
        if row.on() {
            out.push(Known { row, day, title_id });
        }
    }
    Ok(out)
}

/// The events an administrator took away, for the Events page to offer
/// back while they are kept.
pub async fn taken_away(pool: &SqlitePool) -> AppResult<Vec<Known>> {
    let mut out = Vec::new();
    for row in records::all(pool).await? {
        let (Some(title_id), Some(day)) = (row.title_id, row.day()) else {
            continue;
        };
        if row.removed {
            out.push(Known { row, day, title_id });
        }
    }
    Ok(out)
}

pub async fn one(pool: &SqlitePool, slug: &str, with_off: bool) -> AppResult<Option<Known>> {
    Ok(known(pool, with_off)
        .await?
        .into_iter()
        .find(|k| k.row.slug == slug))
}

impl Known {
    pub fn zero_for(&self, tz: chrono_tz::Tz) -> DateTime<Utc> {
        zero(self.day, self.row.pinned(), tz)
    }
    /// When it leaves Home for someone in `tz`.
    pub fn ends_for(&self, tz: chrono_tz::Tz) -> DateTime<Utc> {
        super::ends(self.zero_for(tz), self.row.in_cinemas())
    }
    pub fn phase_for(&self, tz: chrono_tz::Tz, now: DateTime<Utc>) -> Phase {
        phase(now, self.zero_for(tz), self.ends_for(tz))
    }
    /// Until when its badge may be earned by someone in `tz`.
    pub fn badge_until(&self, tz: chrono_tz::Tz) -> DateTime<Utc> {
        super::badge_until(self.row.opens(), self.zero_for(tz), self.ends_for(tz))
    }
    /// What it is called in a sentence: its own name, else the title's.
    pub fn name<'a>(&'a self, title: &'a TitleRow) -> &'a str {
        self.row.name.as_deref().unwrap_or(&title.name)
    }
}

fn accent(row: &EventRow, title: &TitleRow) -> Palette {
    let mut p = catalog::parse_accent(title.accent_json.as_deref());
    if let Some(a) = &row.accent {
        p.accent = a.clone();
    }
    p
}

/// Who is looking, and when: their zone, and which events they hid or
/// already saw open.
pub struct Viewer {
    pub user_id: i64,
    pub tz: chrono_tz::Tz,
    pub now: DateTime<Utc>,
    hidden: HashSet<i64>,
    seen: HashSet<i64>,
    /// Every event hidden at once (Settings → Home, or a hero's menu).
    pub all_hidden: bool,
}

impl Viewer {
    pub async fn load(pool: &SqlitePool, user_id: i64) -> AppResult<Self> {
        Ok(Self {
            user_id,
            tz: crate::announce::time_zone(pool, user_id).await,
            now: Utc::now(),
            hidden: records::hidden_ids(pool, user_id).await?,
            seen: records::seen_ids(pool, user_id).await?,
            all_hidden: records::all_hidden(pool, user_id).await?,
        })
    }
}

/// What the hero, the list and the page share.
async fn summary(pool: &SqlitePool, v: &Viewer, k: &Known, facts: &ItemFacts) -> AppResult<Value> {
    let title = catalog::get_title(pool, k.title_id).await?;
    let z = k.zero_for(v.tz);
    Ok(json!({
        "slug": k.row.slug,
        "name": k.name(&title),
        "opens": k.row.opens(),
        "season": k.row.season,
        "title": facts.item(title.clone()),
        "day": k.day.format("%Y-%m-%d").to_string(),
        "zero": z.stamp(),
        "shows_from": (z - Duration::days(SHOWS_FROM_DAYS)).stamp(),
        "ends_at": k.ends_for(v.tz).stamp(),
        "popularity": k.row.popularity,
        "pinned": k.row.pinned_at.is_some(),
        "phase": k.phase_for(v.tz, v.now),
        "hidden": v.hidden.contains(&k.row.id),
        "seen": v.seen.contains(&k.row.id),
        "accent": accent(&k.row, &title),
    }))
}

/// The events Home draws: live or just out, switched on, not hidden.
pub async fn for_home(pool: &SqlitePool, user_id: i64) -> AppResult<Vec<Value>> {
    let viewer = Viewer::load(pool, user_id).await?;
    let mut out = Vec::new();
    if viewer.all_hidden {
        return Ok(out);
    }
    let mut shown = known(pool, false).await?;
    shown.retain(|k| {
        !viewer.hidden.contains(&k.row.id)
            && matches!(
                k.phase_for(viewer.tz, viewer.now),
                Phase::Live | Phase::Premiered
            )
    });
    if shown.is_empty() {
        return Ok(out);
    }
    let facts = ItemFacts::load_for(pool, user_id, shown.iter().map(|k| k.title_id)).await?;
    for k in shown {
        out.push(summary(pool, &viewer, &k, &facts).await?);
    }
    // The most anticipated first: Home leads with it and turns through the
    // rest. One never listed by TMDB (made by hand) counts as most.
    out.sort_by(|a, b| {
        let pop = |v: &Value| v["popularity"].as_f64().unwrap_or(f64::MAX);
        pop(b)
            .total_cmp(&pop(a))
            .then_with(|| a["zero"].as_str().cmp(&b["zero"].as_str()))
    });
    Ok(out)
}

/// The Events page: now, scheduled and past, hidden ones marked.
pub async fn list(pool: &SqlitePool, user_id: i64, admin: bool) -> AppResult<Value> {
    let viewer = Viewer::load(pool, user_id).await?;
    let (found, away) = (
        known(pool, admin).await?,
        if admin {
            taken_away(pool).await?
        } else {
            Vec::new()
        },
    );
    let titles = found.iter().chain(&away).map(|k| k.title_id);
    let facts = ItemFacts::load_for(pool, user_id, titles).await?;
    let mut events = Vec::new();
    for k in found {
        let mut v = summary(pool, &viewer, &k, &facts).await?;
        v["on"] = json!(k.row.on());
        if admin {
            v["badge"] = badge(pool, user_id, &k.row.slug).await?;
        }
        events.push(v);
    }
    events.sort_by(|a, b| a["zero"].as_str().cmp(&b["zero"].as_str()));
    // What an administrator took away, for administrators only: Undo
    // lasts as long as its toast, and this is how one comes back after.
    let mut removed = Vec::new();
    if admin {
        for k in away {
            removed.push(summary(pool, &viewer, &k, &facts).await?);
        }
        removed.sort_by(|a, b| a["zero"].as_str().cmp(&b["zero"].as_str()));
    }
    Ok(json!({ "events": events, "removed": removed, "all_hidden": viewer.all_hidden }))
}

/// An event's badge, and whether this account holds it.
async fn badge(pool: &SqlitePool, user_id: i64, slug: &str) -> AppResult<Value> {
    let key = super::badge_key(slug);
    Ok(match crate::badges::by_rule(pool, user_id, &key).await? {
        Some((id, name, about, held)) => json!({
            "key": key,
            "name": name,
            "about": about,
            "held": held,
            "picture": format!("/api/badges/{id}/small"),
        }),
        None => Value::Null,
    })
}

/// One event's own page.
pub async fn page(pool: &SqlitePool, user_id: i64, k: &Known) -> AppResult<Value> {
    let viewer = Viewer::load(pool, user_id).await?;
    let facts = ItemFacts::load_for(pool, user_id, [k.title_id]).await?;
    let mut v = summary(pool, &viewer, k, &facts).await?;
    v["on"] = json!(k.row.on());

    // Everyone the viewer may see, and the viewer first: where the title
    // sits in each library.
    let mut people = Vec::new();
    let mut accounts = vec![store::myself(pool, user_id).await?];
    accounts.extend(store::shown_to(pool, user_id).await?);
    for a in accounts {
        let entry = store::get_entry(pool, a.id, k.title_id).await?;
        people.push(json!({
            "who": a.shown,
            "me": a.id == user_id,
            "status": entry.map(|e| e.status),
        }));
    }
    v["people"] = json!(people);
    let b = badge(pool, user_id, &k.row.slug).await?;
    v["badges"] = if b.is_null() { json!([]) } else { json!([b]) };
    Ok(v)
}
