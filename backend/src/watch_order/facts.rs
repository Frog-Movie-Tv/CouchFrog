//! What the providers said about one title's franchise, gathered in one
//! place (`gather`) so that the deciding (`decide`) is a pure function of it,
//! and a case can be recorded once and tested for good
//! (`tests/fixtures/watch_order`).

use std::collections::{BTreeMap, HashMap};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use super::relations::Node;

/// Everything `decide` reads.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Gathered {
    pub seed: Seed,
    #[serde(default)]
    pub anilist: Option<AniListFacts>,
    /// The film's TMDB collection: its name and its films' keys.
    #[serde(default)]
    pub collection: Option<Collection>,
    /// Shows TMDB has by the collection's name (`crate::franchise`), already
    /// checked to be worth listing.
    #[serde(default)]
    pub named_shows: Vec<String>,
    /// Wikidata's items for the title and every film or show it led to.
    #[serde(default)]
    pub wikidata: Vec<WdItem>,
    /// Universes the title is in, each with every member's key.
    #[serde(default)]
    pub universes: Vec<Universe>,
    /// TMDB's facts on every film and show named anywhere above, by key
    /// (`movie/438631`).
    #[serde(default)]
    pub screens: BTreeMap<String, Screen>,
    /// A provider failed along the way: what was found may be short, so it
    /// is not kept over what was worked out before.
    #[serde(skip)]
    pub shaky: bool,
}

/// The title the franchise is worked out for.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Seed {
    /// `movie`, `tv`, `manga` or `book`.
    pub kind: String,
    pub name: String,
    /// Its TMDB key (`tv/1396`), when TMDB has it.
    pub tmdb: Option<String>,
    /// An anime: on AniList, or animated and from Japan on TMDB.
    pub anime: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AniListFacts {
    pub start: i64,
    pub nodes: HashMap<i64, Node>,
    /// The TMDB title, season and offset the anime lists give an AniList
    /// anime (`anime_map`).
    #[serde(default)]
    pub places: HashMap<i64, Place>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Place {
    pub kind: String,
    pub tmdb_id: i64,
    pub season: Option<i64>,
    pub offset: Option<i64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Collection {
    pub id: i64,
    pub name: String,
    pub parts: Vec<String>,
}

/// A film or show as TMDB has it: enough to list it and to follow its
/// characters.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Screen {
    pub kind: String,
    pub tmdb_id: i64,
    pub name: String,
    pub date: Option<String>,
    pub poster_path: Option<String>,
    /// Its top-billed characters (`characters`).
    #[serde(default)]
    pub characters: Vec<String>,
    /// Its TMDB keywords' names, folded.
    #[serde(default)]
    pub keywords: Vec<String>,
    /// Worth listing anywhere (`quality::judge`): a universe leaves out its
    /// making-ofs, shorts and web extras by this.
    #[serde(default = "yes")]
    pub listable: bool,
    /// A short (a film under 40 minutes, a show of episodes under 15): an
    /// extra, never numbered.
    #[serde(default)]
    pub short: bool,
    /// A documentary: a making-of is no part of a story.
    #[serde(default)]
    pub documentary: bool,
    /// Animated: a cartoon of a live-action franchise is a spin-off of it.
    #[serde(default)]
    pub animated: bool,
}

fn yes() -> bool {
    true
}

/// TMDB's genres for documentaries and animation, the same for films and
/// shows.
const DOCUMENTARY: i64 = 99;
const ANIMATION: i64 = 16;

fn has_genre(v: &Value, genre: i64) -> bool {
    v["genres"]
        .as_array()
        .into_iter()
        .flatten()
        .chain(v["genre_ids"].as_array().into_iter().flatten())
        .any(|g| g["id"].as_i64().or_else(|| g.as_i64()) == Some(genre))
}

/// A film under 40 minutes, a show whose episodes run under 15.
fn is_short(kind: &str, v: &Value) -> bool {
    if kind == "movie" {
        return v["runtime"].as_i64().is_some_and(|m| m > 0 && m < 40);
    }
    let longest = v["episode_run_time"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_i64)
        .max();
    longest.is_some_and(|m| m > 0 && m < 15)
}

impl Screen {
    pub fn key(&self) -> String {
        format!("{}/{}", self.kind, self.tmdb_id)
    }

    /// From TMDB's detail of a film or show, or a list item.
    pub fn from_tmdb(kind: &str, v: &Value) -> Option<Screen> {
        let name = v["title"].as_str().or_else(|| v["name"].as_str())?;
        let date = v["release_date"]
            .as_str()
            .or_else(|| v["first_air_date"].as_str())
            .filter(|d| !d.is_empty())
            .map(str::to_string);
        let keywords = v["keywords"]["keywords"]
            .as_array()
            .or_else(|| v["keywords"]["results"].as_array())
            .into_iter()
            .flatten()
            .filter_map(|k| k["name"].as_str())
            .map(crate::text::fold)
            .collect();
        Some(Screen {
            kind: kind.to_string(),
            tmdb_id: v["id"].as_i64()?,
            name: name.to_string(),
            date,
            poster_path: v["poster_path"].as_str().map(str::to_string),
            characters: characters(&v["credits"]["cast"]),
            keywords,
            short: is_short(kind, v),
            documentary: has_genre(v, DOCUMENTARY),
            animated: has_genre(v, ANIMATION),
            listable: crate::quality::judge(
                &crate::quality::Facts::from_tmdb(kind, v),
                crate::quality::thresholds(),
            )
            .tier
                == crate::quality::Tier::Listable,
        })
    }
}

/// A Wikidata item for a film or show, and the links that matter here.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct WdItem {
    pub qid: String,
    /// Its TMDB key.
    pub tmdb: Option<String>,
    /// What it is and its genres (P31, P136), folded English labels.
    #[serde(default)]
    pub types: Vec<String>,
    /// P155 and P156.
    #[serde(default)]
    pub follows: Vec<Link>,
    #[serde(default)]
    pub followed_by: Vec<Link>,
    /// P144: what it is based on.
    #[serde(default)]
    pub based_on: Vec<Link>,
    /// P4969: what was made from it.
    #[serde(default)]
    pub derivatives: Vec<Link>,
    /// P179: the series it is part of.
    #[serde(default)]
    pub series: Vec<String>,
    /// P8345: its media franchise.
    #[serde(default)]
    pub franchises: Vec<String>,
    /// P1434: the fictional universe it takes place in.
    #[serde(default)]
    pub universes: Vec<String>,
}

/// The other end of a Wikidata link, and its TMDB key when it is a film or
/// show TMDB has.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Link {
    pub qid: String,
    pub tmdb: Option<String>,
}

/// A universe a title is in, and all of it.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Universe {
    /// Where it was found: `keyword:180547` or `wikidata:Q642878`.
    pub key: String,
    pub name: String,
    pub members: Vec<String>,
}

/// The top-billed characters of a cast, each as its names folded and joined
/// by `|` ("tony stark|iron man"). Billing past the first eight, and anyone
/// playing themselves, uncredited or in a cameo, is not a character a story
/// follows.
pub fn characters(cast: &Value) -> Vec<String> {
    let mut billed: Vec<Value> = cast.as_array().cloned().unwrap_or_default();
    billed.sort_by_key(|c| c["order"].as_i64().unwrap_or(i64::MAX));
    billed.truncate(TOP_BILLED);
    characters_of(&billed)
}

/// Each credit's character, by every name, cameos and oneself left out.
fn characters_of(billed: &[Value]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for c in billed {
        let Some(raw) = c["character"].as_str() else {
            continue;
        };
        let folded = crate::text::fold(raw);
        if ["uncredited", "cameo", "archive footage"]
            .iter()
            .any(|w| folded.contains(w))
        {
            continue;
        }
        let names: Vec<String> = folded
            .split(['/', ';'])
            .filter_map(character_name)
            .collect();
        if names.is_empty() {
            continue;
        }
        let joined = names.join("|");
        if !out.contains(&joined) {
            out.push(joined);
        }
    }
    out
}

/// How many of a cast's names count as top-billed.
pub const TOP_BILLED: usize = 8;

/// A show's characters who come back, from its whole run's credits (TMDB's
/// `aggregate_credits`): a show bills its latest season only, so Yelena
/// Belova, three of Hawkeye's six episodes, is missing from its credits.
/// In at least three episodes, or half of a short run; one appearance is
/// a cameo whoever plays it.
pub fn recurring(aggregate: &Value, episodes: i64) -> Vec<String> {
    let least = 3.min((episodes + 1) / 2).max(2);
    let cast: Vec<Value> = aggregate["cast"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|c| c["total_episode_count"].as_i64().unwrap_or(0) >= least)
        .take(RECURRING_MOST)
        .enumerate()
        .flat_map(|(i, c)| {
            // Each role as a credit of its own, in the order TMDB ranks them.
            c["roles"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|r| r["episode_count"].as_i64().unwrap_or(0) >= least)
                .map(move |r| json!({ "order": i, "character": r["character"] }))
                .collect::<Vec<_>>()
        })
        .collect();
    let mut out = Vec::new();
    for c in cast {
        for name in characters_of(&[c]) {
            if !out.contains(&name) {
                out.push(name);
            }
        }
    }
    out
}

/// How many of a run's recurring characters are read: enough for an
/// ensemble, not the whole guest list of a long show.
const RECURRING_MOST: usize = 24;

/// One name for a character, as two casts are compared: brackets ("(voice)")
/// and punctuation out, "Dr." off the front. Nothing for playing oneself.
fn character_name(raw: &str) -> Option<String> {
    let mut plain = String::with_capacity(raw.len());
    let mut depth = 0;
    for c in raw.chars() {
        match c {
            '(' | '[' => depth += 1,
            ')' | ']' => depth -= 1,
            c if depth == 0 => plain.push(if c.is_alphanumeric() { c } else { ' ' }),
            _ => {}
        }
    }
    let words: Vec<&str> = plain.split_whitespace().collect();
    let words = match words.first() {
        Some(&"dr" | &"doctor") if words.len() > 1 => &words[1..],
        _ => &words[..],
    };
    let name = words.join(" ");
    if matches!(
        name.as_str(),
        "himself" | "herself" | "themselves" | "self" | "narrator" | "host"
    ) || name.starts_with("himself ")
        || name.starts_with("herself ")
        || name.chars().count() < 3
    {
        return None;
    }
    Some(name)
}

/// How many of `one`'s characters are also in `other`, by any of their names.
pub fn shared_characters(one: &[String], other: &[String]) -> usize {
    let theirs: Vec<&str> = other.iter().flat_map(|c| c.split('|')).collect();
    one.iter()
        .filter(|c| c.split('|').any(|n| theirs.contains(&n)))
        .count()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_character_is_read_by_every_name_and_cameos_are_not() {
        let cast = json!([
            { "order": 1, "character": "Clint Barton / Hawkeye" },
            { "order": 0, "character": "Dr. Stephen Strange" },
            { "order": 2, "character": "Himself" },
            { "order": 3, "character": "Stan Lee (uncredited)" },
            { "order": 4, "character": "Natasha Romanoff (voice)" },
            { "order": 5, "character": "Maria Hill" },
            { "order": 6, "character": "Nick Fury" },
            { "order": 7, "character": "Phil Coulson" },
            { "order": 20, "character": "Thor" },
        ]);
        // Thor is billed ninth: past the top eight.
        assert_eq!(
            characters(&cast),
            [
                "stephen strange",
                "clint barton|hawkeye",
                "natasha romanoff",
                "maria hill",
                "nick fury",
                "phil coulson"
            ]
        );
    }

    #[test]
    fn a_show_counts_who_comes_back_not_who_drops_in() {
        let aggregate = json!({ "cast": [
            { "total_episode_count": 6, "roles": [{ "character": "Clint Barton / Hawkeye", "episode_count": 6 }] },
            { "total_episode_count": 3, "roles": [{ "character": "Yelena Belova", "episode_count": 3 }] },
            { "total_episode_count": 1, "roles": [{ "character": "Wilson Fisk / Kingpin", "episode_count": 1 }] },
            { "total_episode_count": 2, "roles": [{ "character": "Himself", "episode_count": 2 }] },
        ]});
        assert_eq!(
            recurring(&aggregate, 6),
            ["clint barton|hawkeye", "yelena belova"]
        );
        // A run of two: one episode is half of it, but never enough alone.
        assert_eq!(recurring(&aggregate, 2).len(), 2);
    }

    #[test]
    fn shared_characters_count_each_once() {
        let a = vec![
            "tony stark|iron man".to_string(),
            "pepper potts".to_string(),
        ];
        let b = vec!["iron man".to_string(), "tony stark".to_string()];
        assert_eq!(shared_characters(&a, &b), 1);
    }
}
