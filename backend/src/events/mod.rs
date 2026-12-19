//! Events: a countdown on Home to a film's release, and the films in
//! cinemas now. They make themselves (`auto`) from what TMDB lists in
//! cinemas and coming to them here, the most anticipated first; an
//! administrator only takes one away. Everything follows from the title:
//! the day it opens, its picture, its accent, and one badge drawn from its
//! poster for seeing it while it is in cinemas.
//!
//! - `auto`: which films get an event, read from TMDB's lists.
//! - `make`: an event from a title, and the day that title opens here.
//! - `records`: the `event*` tables.
//! - `badge`: the event's badge, drawn once from the poster and kept.
//! - `sync`: the worker's minute: days checked, badges drawn, people told,
//!   and an event taken away once its film has left cinemas, with its
//!   badge when nobody earned it.
//! - `view`: an event as one account sees it, for Home and the pages.
//! - here: the decisions, as pure functions on plain values.
//!
//! Zero is midnight on the day it opens, wherever each person is, the same
//! rule as a film announced with a day alone, unless an administrator pins
//! one moment for everyone.

pub mod auto;
pub mod badge;
pub mod make;
pub mod records;
pub mod sync;
pub mod view;

use chrono::{DateTime, Duration, NaiveDate, NaiveTime, TimeZone, Utc};
use chrono_tz::Tz;
use serde::Serialize;

/// How long before zero an event is on Home.
pub const SHOWS_FROM_DAYS: i64 = 45;
/// How long after zero it stays at least, before it is taken away for good.
pub const ENDS_AFTER_DAYS: i64 = 7;
/// How long after zero a season's or a streamed film's badge may be earned.
pub const OPENING_DAYS: i64 = 3;
/// A film stays this long after TMDB last listed it in cinemas: the list is
/// read every few hours, and one missed reading should not end it.
pub const CINEMA_GRACE_DAYS: i64 = 3;
/// However long TMDB keeps listing a film, its event ends this long after
/// zero: a few re-releases sit on the now-playing list for months.
pub const CINEMA_MAX_DAYS: i64 = 90;

/// Where an event is in its life, for one viewer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Phase {
    /// Not on Home yet.
    Scheduled,
    /// Counting down.
    Live,
    /// Out, and still on Home for a while.
    Premiered,
    /// Over, until the worker takes it away.
    Past,
}

/// The moment an event opens for someone in `tz`.
pub fn zero(day: NaiveDate, pinned: Option<DateTime<Utc>>, tz: Tz) -> DateTime<Utc> {
    if let Some(at) = pinned {
        return at;
    }
    // A zone that skips midnight for summer time starts the day an hour on.
    [
        NaiveTime::MIN,
        NaiveTime::from_hms_opt(1, 0, 0).unwrap_or(NaiveTime::MIN),
    ]
    .into_iter()
    .find_map(|t| tz.from_local_datetime(&day.and_time(t)).earliest())
    .map(|at| at.with_timezone(&Utc))
    .unwrap_or_else(|| Utc.from_utc_datetime(&day.and_time(NaiveTime::MIN)))
}

/// Where an event is for someone whose zero is `zero`; `ends` is when it
/// leaves (`ends`).
pub fn phase(now: DateTime<Utc>, zero: DateTime<Utc>, ends: DateTime<Utc>) -> Phase {
    if now < zero - Duration::days(SHOWS_FROM_DAYS) {
        Phase::Scheduled
    } else if now < zero {
        Phase::Live
    } else if now < ends {
        Phase::Premiered
    } else {
        Phase::Past
    }
}

/// When an event leaves, from its zero: a week on, or for a film in
/// cinemas, while TMDB still lists it there (and a few days more), never
/// past `CINEMA_MAX_DAYS`.
pub fn ends(zero: DateTime<Utc>, in_cinemas: Option<DateTime<Utc>>) -> DateTime<Utc> {
    let least = zero + Duration::days(ENDS_AFTER_DAYS);
    match in_cinemas {
        Some(seen) => (seen + Duration::days(CINEMA_GRACE_DAYS))
            .max(least)
            .min(zero + Duration::days(CINEMA_MAX_DAYS)),
        None => least,
    }
}

/// Over for everyone, wherever they are: the last zone to reach midnight
/// (UTC−12) is twelve hours behind UTC. The worker then takes it away.
pub fn over(
    day: NaiveDate,
    pinned: Option<DateTime<Utc>>,
    in_cinemas: Option<DateTime<Utc>>,
    now: DateTime<Utc>,
) -> bool {
    let last = pinned.unwrap_or_else(|| {
        Utc.from_utc_datetime(&day.and_time(NaiveTime::MIN)) + Duration::hours(12)
    });
    now >= ends(last, in_cinemas)
}

/// The three things an account is told, and when.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Milestone {
    Week,
    Tomorrow,
    Out,
}

impl Milestone {
    pub fn key(self) -> &'static str {
        match self {
            Milestone::Week => "week",
            Milestone::Tomorrow => "tomorrow",
            Milestone::Out => "out",
        }
    }
}

/// The milestone due now, if any. Each is told only in the hours after its
/// moment, so a server that was away does not say "a week to go" days late.
pub fn milestone(now: DateTime<Utc>, zero: DateTime<Utc>) -> Option<Milestone> {
    [
        (Milestone::Week, Duration::days(7), Duration::hours(12)),
        (Milestone::Tomorrow, Duration::days(1), Duration::hours(6)),
        (Milestone::Out, Duration::zero(), Duration::hours(12)),
    ]
    .into_iter()
    .find(|(_, before, window)| {
        let at = zero - *before;
        now >= at && now < at + *window
    })
    .map(|(m, _, _)| m)
}

/// Until when the badge may be earned: a film in cinemas, while it is there
/// (`ends`); a season or a streamed film, its first three days.
pub fn badge_until(opens: &str, zero: DateTime<Utc>, ends: DateTime<Utc>) -> DateTime<Utc> {
    if opens == "cinemas" {
        ends
    } else {
        zero + Duration::days(OPENING_DAYS)
    }
}

/// Opening Night: a watch of the event's own title from zero until
/// `badge_until`.
pub fn on_opening(watched_at: DateTime<Utc>, zero: DateTime<Utc>, until: DateTime<Utc>) -> bool {
    watched_at >= zero && watched_at < until
}

/// The key of an event's badge, in `badge.rule`. The badge outlives the
/// event: it is a picture kept in its row, not drawn from anything here.
pub fn badge_key(slug: &str) -> String {
    format!("event.{slug}.opening")
}

/// Whether a badge's rule is an event's.
pub fn is_badge_key(rule: &str) -> bool {
    rule.starts_with("event.") && rule.ends_with(".opening")
}

/// An event's address, from its name: lower case words and dashes.
pub fn slug_of(name: &str) -> String {
    let mut out = String::new();
    for c in crate::text::fold(name).chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
        } else if !out.ends_with('-') && !out.is_empty() {
            out.push('-');
        }
    }
    let out: String = out.trim_end_matches('-').chars().take(48).collect();
    let out = out.trim_end_matches('-').to_string();
    if out.is_empty() {
        "event".into()
    } else {
        out
    }
}

/// Where it opens, from what TMDB says: a release type of 4 is digital,
/// anything earlier is a cinema; a show's first season streams, a later
/// one is a new season.
pub fn opens(kind: &str, release_type: Option<i64>, season: Option<i64>) -> &'static str {
    match kind {
        "movie" if release_type == Some(4) => "streaming",
        "movie" => "cinemas",
        _ if season.is_some_and(|s| s > 1) => "season",
        _ => "streaming",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(s: &str) -> DateTime<Utc> {
        DateTime::parse_from_rfc3339(s).unwrap().with_timezone(&Utc)
    }
    fn day(s: &str) -> NaiveDate {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
    }

    #[test]
    fn zero_is_midnight_where_each_person_is() {
        let d = day("2026-12-18");
        assert_eq!(
            zero(d, None, chrono_tz::Europe::Brussels),
            at("2026-12-17T23:00:00Z")
        );
        assert_eq!(
            zero(d, None, chrono_tz::America::New_York),
            at("2026-12-18T05:00:00Z")
        );
        assert_eq!(zero(d, None, chrono_tz::UTC), at("2026-12-18T00:00:00Z"));
    }

    #[test]
    fn a_pinned_moment_is_the_same_for_everyone() {
        let pin = at("2026-12-18T03:00:00Z");
        for tz in [chrono_tz::Asia::Tokyo, chrono_tz::America::Los_Angeles] {
            assert_eq!(zero(day("2026-12-18"), Some(pin), tz), pin);
        }
    }

    #[test]
    fn a_zone_that_skips_midnight_starts_the_day_an_hour_on() {
        // Santiago moved its clocks from 00:00 to 01:00 on 2026-09-06.
        let z = zero(day("2026-09-06"), None, chrono_tz::America::Santiago);
        assert_eq!(
            z.with_timezone(&chrono_tz::America::Santiago)
                .format("%H:%M")
                .to_string(),
            "01:00"
        );
        let z = zero(day("2026-10-25"), None, chrono_tz::Europe::Brussels);
        assert_eq!(z, at("2026-10-24T22:00:00Z"));
    }

    #[test]
    fn phases_follow_the_days_around_zero() {
        let z = at("2026-12-18T00:00:00Z");
        let p = |now: &str| phase(at(now), z, ends(z, None));
        assert_eq!(p("2026-11-02T00:00:00Z"), Phase::Scheduled);
        assert_eq!(p("2026-11-03T00:00:00Z"), Phase::Live);
        assert_eq!(p("2026-12-17T23:59:59Z"), Phase::Live);
        assert_eq!(p("2026-12-18T00:00:00Z"), Phase::Premiered);
        assert_eq!(p("2026-12-24T23:59:59Z"), Phase::Premiered);
        assert_eq!(p("2026-12-25T00:00:00Z"), Phase::Past);
    }

    #[test]
    fn an_event_is_over_a_week_after_the_last_zone_opens() {
        let d = day("2026-12-18");
        assert!(!over(d, None, None, at("2026-12-25T11:59:00Z")));
        assert!(over(d, None, None, at("2026-12-25T12:00:00Z")));
        let pin = at("2026-12-18T03:00:00Z");
        assert!(!over(d, Some(pin), None, at("2026-12-25T02:59:00Z")));
        assert!(over(d, Some(pin), None, at("2026-12-25T03:00:00Z")));
    }

    #[test]
    fn a_film_stays_while_it_is_in_cinemas() {
        let d = day("2026-12-18");
        let seen = Some(at("2027-01-20T00:00:00Z"));
        assert!(!over(d, None, seen, at("2027-01-22T00:00:00Z")));
        assert!(over(d, None, seen, at("2027-01-23T12:00:00Z")));
        // Listed only on its first day: still the week every event has.
        let early = Some(at("2026-12-18T06:00:00Z"));
        assert!(!over(d, None, early, at("2026-12-24T00:00:00Z")));
        // Listed for ever: gone after CINEMA_MAX_DAYS all the same.
        let z = at("2026-12-18T00:00:00Z");
        let late = Some(at("2027-06-01T00:00:00Z"));
        assert_eq!(ends(z, late), z + Duration::days(CINEMA_MAX_DAYS));
    }

    #[test]
    fn milestones_are_told_in_their_hours_only() {
        let z = at("2026-12-18T00:00:00Z");
        let m = |now: &str| milestone(at(now), z);
        assert_eq!(m("2026-12-11T00:00:00Z"), Some(Milestone::Week));
        assert_eq!(m("2026-12-11T11:59:00Z"), Some(Milestone::Week));
        assert_eq!(m("2026-12-11T12:00:00Z"), None);
        assert_eq!(m("2026-12-17T02:00:00Z"), Some(Milestone::Tomorrow));
        assert_eq!(m("2026-12-18T00:00:00Z"), Some(Milestone::Out));
        assert_eq!(m("2026-12-19T00:00:00Z"), None);
    }

    #[test]
    fn a_season_gives_its_badge_in_the_three_days_from_zero() {
        let z = at("2026-12-18T00:00:00Z");
        let until = badge_until("season", z, ends(z, None));
        assert!(on_opening(at("2026-12-18T19:00:00Z"), z, until));
        assert!(on_opening(at("2026-12-20T23:59:00Z"), z, until));
        assert!(!on_opening(at("2026-12-21T00:00:00Z"), z, until));
        assert!(!on_opening(at("2026-12-17T23:00:00Z"), z, until));
    }

    #[test]
    fn a_film_gives_its_badge_while_it_is_in_cinemas() {
        let z = at("2026-12-18T00:00:00Z");
        let until = badge_until("cinemas", z, ends(z, Some(at("2027-01-10T00:00:00Z"))));
        assert!(on_opening(at("2027-01-05T20:00:00Z"), z, until));
        assert!(!on_opening(at("2027-01-14T00:00:00Z"), z, until));
        assert!(!on_opening(at("2026-12-17T23:00:00Z"), z, until));
    }

    #[test]
    fn slugs_are_words_and_dashes() {
        assert_eq!(slug_of("Avengers: Doomsday"), "avengers-doomsday");
        assert_eq!(slug_of("Pokémon — The Movie!"), "pokemon-the-movie");
        assert_eq!(slug_of("  ??  "), "event");
        assert!(slug_of(&"a ".repeat(60)).len() <= 48);
    }

    #[test]
    fn where_it_opens() {
        assert_eq!(opens("movie", Some(3), None), "cinemas");
        assert_eq!(opens("movie", Some(4), None), "streaming");
        assert_eq!(opens("movie", None, None), "cinemas");
        assert_eq!(opens("tv", None, Some(1)), "streaming");
        assert_eq!(opens("tv", None, Some(3)), "season");
    }

    #[test]
    fn badge_keys_are_recognised() {
        assert!(is_badge_key(&badge_key("avengers-doomsday")));
        assert!(!is_badge_key("event.avengers-doomsday.ready"));
        assert!(!is_badge_key("films.1"));
    }
}
