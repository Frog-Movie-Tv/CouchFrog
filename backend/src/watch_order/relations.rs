//! An anime's franchise from its relations on AniList.
//!
//! The walk starts at the anime asked about, climbs to its parent when it is
//! a side story, then follows prequels and sequels both ways: that is the main
//! line, ordered by when each began. Everything else the main line points at
//! hangs off it, one step away and no further, so a franchise never wanders
//! into another through a shared spin-off. Manga and novels are its source.
//!
//! It is pure: the nodes it is given are all it knows. When it needs one it
//! has not been given it says which (`Walk::Need`), and `gather` asks AniList
//! and walks again, until it has them all or the walk is capped.

use std::collections::{HashMap, HashSet, VecDeque};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::Role;

/// The most anime one franchise reads from AniList, and the most steps from
/// the start: past either the walk is written up as it stands, and logged.
pub const MOST_NODES: usize = 60;
pub const MOST_STEPS: usize = 15;

/// What a relation's other end says of itself, without being asked for.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Work {
    pub id: i64,
    /// AniList's type: `ANIME` or `MANGA`.
    #[serde(rename = "type")]
    pub kind: String,
    pub format: Option<String>,
    /// `YYYY-MM-DD`, or as much of it as AniList knows.
    pub date: Option<String>,
    pub name: String,
    pub poster: Option<String>,
    /// How long all of it runs, in minutes, when AniList says.
    #[serde(default)]
    pub minutes: Option<i64>,
}

impl Work {
    fn is_anime(&self) -> bool {
        self.kind == "ANIME"
    }
}

/// One anime as AniList answers for it: itself and its relations.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Node {
    pub work: Work,
    /// What it was made from, in AniList's words (`MANGA`, `ORIGINAL`, …).
    pub source: Option<String>,
    pub episodes: Option<i64>,
    /// Minutes an episode runs.
    #[serde(default)]
    pub duration: Option<i64>,
    pub edges: Vec<(String, Work)>,
}

/// An episode this long is a film's length: a special that runs it is the
/// story, not an extra.
const FEATURE_MINUTES: i64 = 45;

/// The relations that make the main line.
const LINE: &[&str] = &["PREQUEL", "SEQUEL"];

/// Whether a work is a series: TV, a short TV run or a web series.
fn a_series(w: &Work) -> bool {
    matches!(w.format.as_deref(), Some("TV" | "TV_SHORT" | "ONA"))
}

/// A single episode AniList files as an alternative of one series and as
/// the prequel or sequel of another: Steins;Gate's 23β, the other ending
/// that Steins;Gate 0 follows. It joins the two lines, so each is in the
/// other's order and Steins;Gate is never a spin-off of its own sequel.
fn bridge(node: &Node) -> bool {
    let one_episode = matches!(node.work.format.as_deref(), Some("OVA" | "SPECIAL" | "ONA"))
        && node.episodes.is_none_or(|n| n <= 1);
    one_episode
        && node
            .edges
            .iter()
            .any(|(r, w)| r == "ALTERNATIVE" && w.is_anime() && a_series(w))
        && node
            .edges
            .iter()
            .any(|(r, w)| LINE.contains(&r.as_str()) && w.is_anime())
}

/// What a relation off the main line makes of the anime at its other end.
fn extra_role(relation: &str) -> Option<(Role, Option<&'static str>)> {
    Some(match relation {
        "SIDE_STORY" => (Role::Special, None),
        "SPIN_OFF" => (Role::SpinOff, None),
        "ALTERNATIVE" => (Role::SpinOff, Some("Alternative telling")),
        "CHARACTER" => (Role::SpinOff, None),
        "SUMMARY" | "COMPILATION" => (Role::Recap, None),
        _ => return None,
    })
}

/// What an anime can have been made from that counts as written.
const WRITTEN: &[&str] = &[
    "MANGA",
    "LIGHT_NOVEL",
    "NOVEL",
    "WEB_NOVEL",
    "VISUAL_NOVEL",
    "DOUJINSHI",
    "PICTURE_BOOK",
];

/// One step of the walk.
#[derive(Debug, Clone, PartialEq)]
pub enum Walk {
    /// These anime are needed before the walk can go on.
    Need(Vec<i64>),
    Done(Found),
}

/// A finished walk.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Found {
    /// The main line, in release order, with each one's role there: a
    /// special or a recap on the line stays on it, but is not numbered.
    pub line: Vec<(Work, Role)>,
    /// What hangs off the main line, with its role and a note.
    pub extras: Vec<(Work, Role, Option<&'static str>)>,
    /// The manga and novels it was made from.
    pub sources: Vec<Work>,
    /// The walk stopped at its limit before it had everything.
    pub capped: bool,
}

/// A recap by its name, when AniList files it on the line as a sequel.
fn looks_like_recap(name: &str) -> bool {
    let folded = crate::text::fold(name);
    folded.contains("recap") || folded.contains("compilation")
}

/// Walk from `start` through what `nodes` holds. `give_up` writes the walk
/// up with what it has, the ends it could not open counted as they are.
pub fn walk(start: i64, nodes: &HashMap<i64, Node>, give_up: bool) -> Walk {
    let mut need: Vec<i64> = Vec::new();

    // A side story's parent is where its franchise is: up to four steps.
    let mut root = start;
    let mut climbed = HashSet::from([start]);
    for _ in 0..4 {
        let Some(node) = nodes.get(&root) else {
            if !give_up {
                return Walk::Need(vec![root]);
            }
            break;
        };
        let has_line = node
            .edges
            .iter()
            .any(|(r, w)| LINE.contains(&r.as_str()) && w.is_anime());
        let parent = node
            .edges
            .iter()
            .find(|(r, w)| r == "PARENT" && w.is_anime() && !climbed.contains(&w.id));
        match parent {
            Some((_, w)) if !has_line => {
                climbed.insert(w.id);
                root = w.id;
            }
            _ => break,
        }
    }

    // The main line: prequels and sequels, both ways, each once.
    let mut line: Vec<Work> = Vec::new();
    let mut seen: HashSet<i64> = HashSet::new();
    let mut queue: VecDeque<(i64, usize)> = VecDeque::from([(root, 0)]);
    let mut capped = false;
    let mut stubs: HashMap<i64, Work> = HashMap::new();
    while let Some((id, depth)) = queue.pop_front() {
        if !seen.insert(id) {
            continue;
        }
        if seen.len() > MOST_NODES {
            capped = true;
            break;
        }
        let Some(node) = nodes.get(&id) else {
            if give_up {
                if let Some(stub) = stubs.get(&id) {
                    line.push(stub.clone());
                }
            } else {
                need.push(id);
            }
            continue;
        };
        line.push(node.work.clone());
        if depth >= MOST_STEPS {
            capped = true;
            continue;
        }
        let bridging = bridge(node);
        for (relation, other) in &node.edges {
            if !other.is_anime() || seen.contains(&other.id) {
                continue;
            }
            let on_the_line = LINE.contains(&relation.as_str())
                || (relation == "ALTERNATIVE" && bridging && a_series(other))
                || (relation == "ALTERNATIVE" && a_series(&node.work) && {
                    // An alternative episode of this series may bridge to
                    // another line: it has to be read to know.
                    match nodes.get(&other.id) {
                        Some(n) => bridge(n),
                        None => {
                            if !give_up
                                && matches!(other.format.as_deref(), Some("OVA" | "SPECIAL"))
                            {
                                need.push(other.id);
                            }
                            false
                        }
                    }
                });
            if on_the_line {
                stubs.entry(other.id).or_insert_with(|| other.clone());
                queue.push_back((other.id, depth + 1));
            }
        }
    }
    if !need.is_empty() {
        need.sort_unstable();
        need.dedup();
        return Walk::Need(need);
    }

    // Music videos are no part of watching a franchise.
    line.retain(|w| w.format.as_deref() != Some("MUSIC"));
    line.sort_by(|a, b| {
        let day = |w: &Work| (w.date.is_none(), w.date.clone().unwrap_or_default());
        day(a).cmp(&day(b)).then(a.id.cmp(&b.id))
    });
    let on_line: HashSet<i64> = line.iter().map(|w| w.id).collect();

    let mut extras: Vec<(Work, Role, Option<&'static str>)> = Vec::new();
    let mut characters_only: HashSet<i64> = HashSet::new();
    let mut sources: Vec<Work> = Vec::new();
    for work in &line {
        let Some(node) = nodes.get(&work.id) else {
            continue;
        };
        for (relation, other) in &node.edges {
            if other.is_anime() {
                let Some((role, note)) = extra_role(relation) else {
                    continue;
                };
                if on_line.contains(&other.id)
                    || other.format.as_deref() == Some("MUSIC")
                    || is_advert(other)
                    || extras.iter().any(|(w, _, _)| w.id == other.id)
                {
                    continue;
                }
                // A film told again from a series is the series retold
                // (Attack on Titan's Crimson Bow and Arrow): a recap.
                let (role, note) = if relation == "ALTERNATIVE"
                    && other.format.as_deref() == Some("MOVIE")
                    && node
                        .work
                        .format
                        .as_deref()
                        .is_some_and(|f| f == "TV" || f == "ONA")
                {
                    (Role::Recap, Some("Retells the series"))
                } else {
                    (role, note)
                };
                if relation == "CHARACTER" {
                    characters_only.insert(other.id);
                }
                extras.push((other.clone(), role, note));
            }
        }
    }

    // The one asked about is always in its franchise: a spin-off of a
    // spin-off the line never reaches is still listed, as what it is.
    if !on_line.contains(&start) && !extras.iter().any(|(w, _, _)| w.id == start) {
        if let Some(node) = nodes.get(&start) {
            extras.push((node.work.clone(), Role::SpinOff, None));
        }
    }

    // Beside a series, an OVA, a special or a single episode on the line
    // is an extra (Attack on Titan's No Regrets, One Piece's MONSTERS), unless
    // it runs as long as a film: AniList files Attack on Titan's ending, The
    // Final Chapters, as two specials.
    let facts = |w: &Work| nodes.get(&w.id).map(|n| (n.episodes, n.duration));
    let is_series = |w: &Work| {
        matches!(w.format.as_deref(), Some("TV" | "TV_SHORT" | "ONA"))
            && facts(w).and_then(|f| f.0).is_none_or(|n| n > 1)
    };
    let beside_series = line.iter().any(is_series);
    let line: Vec<(Work, Role)> = line
        .into_iter()
        .map(|w| {
            let (episodes, minutes) = facts(&w).unwrap_or((None, None));
            let feature = minutes.is_some_and(|m| m >= FEATURE_MINUTES);
            let minor = matches!(w.format.as_deref(), Some("OVA" | "SPECIAL"))
                || (w.format.as_deref() != Some("MOVIE") && episodes == Some(1));
            let role = if looks_like_recap(&w.name) {
                Role::Recap
            } else if beside_series && minor && !feature {
                Role::Special
            } else {
                Role::Main
            };
            (w, role)
        })
        .collect();

    // What the main line was made from: a manga it names as its source, or
    // one it names as an adaptation when the anime says it came from writing
    // and the manga came first (Gachiakuta files its manga that way; a
    // novelisation of the anime comes after it). An OVA's one-shot is not the
    // franchise's source.
    for (work, role) in &line {
        let Some(node) = nodes.get(&work.id).filter(|_| role.is_main()) else {
            continue;
        };
        let written = node.source.as_deref().is_some_and(|s| WRITTEN.contains(&s));
        for (relation, other) in &node.edges {
            if other.is_anime() {
                continue;
            }
            let earlier = match (&other.date, &work.date) {
                (Some(a), Some(b)) => a.get(..4) <= b.get(..4),
                _ => false,
            };
            let source = relation == "SOURCE" || (relation == "ADAPTATION" && written && earlier);
            if source && !sources.iter().any(|s| s.id == other.id) {
                sources.push(other.clone());
            }
        }
    }
    sources.sort_by(|a, b| a.date.cmp(&b.date));

    // A character's own piece belongs only when it carries the franchise's
    // name: AniList links One Piece to Dragon Ball Z and Toriko through a
    // crossover's characters.
    let mains: Vec<&str> = line
        .iter()
        .filter(|(_, r)| r.is_main())
        .map(|(w, _)| w.name.as_str())
        .collect();
    let franchise = super::common_name(&mains).map(|n| crate::text::words(&n).join(" "));
    extras.retain(|(w, role, _)| {
        *role != Role::SpinOff
            || !characters_only.contains(&w.id)
            || franchise
                .as_ref()
                .is_some_and(|f| crate::text::words(&w.name).join(" ").contains(f.as_str()))
    });
    Walk::Done(Found {
        line,
        extras,
        sources,
        capped,
    })
}

/// The fields `gather` asks AniList for, one anime at a time.
pub const QUERY: &str = "query ($id: Int) {
  Media(id: $id) {
    id type format source episodes duration title { english romaji } coverImage { extraLarge }
    startDate { year month day }
    relations { edges { relationType node {
      id type format episodes duration title { english romaji } coverImage { extraLarge }
      startDate { year month day } } } }
  }
}";

fn work_of(media: &Value) -> Option<Work> {
    let name = media["title"]["english"]
        .as_str()
        .filter(|s| !s.trim().is_empty())
        .or_else(|| media["title"]["romaji"].as_str())?;
    Some(Work {
        id: media["id"].as_i64()?,
        kind: media["type"].as_str().unwrap_or("ANIME").to_string(),
        format: media["format"].as_str().map(str::to_string),
        date: date(&media["startDate"]),
        name: name.to_string(),
        poster: crate::anilist::media::image_path(media["coverImage"]["extraLarge"].as_str()),
        minutes: media["duration"]
            .as_i64()
            .map(|d| d * media["episodes"].as_i64().unwrap_or(1).max(1)),
    })
}

/// An advert or a promotional clip: a minute or two in all (Los Angeles
/// Lakers x One Piece, a car maker's tie-in). Never part of an order.
const ADVERT_MINUTES: i64 = 3;

fn is_advert(w: &Work) -> bool {
    w.minutes.is_some_and(|m| m <= ADVERT_MINUTES) && w.format.as_deref() != Some("TV_SHORT")
}

/// AniList's date, as much as it knows of it.
fn date(d: &Value) -> Option<String> {
    let year = d["year"].as_i64()?;
    Some(match (d["month"].as_i64(), d["day"].as_i64()) {
        (Some(m), Some(day)) => format!("{year:04}-{m:02}-{day:02}"),
        (Some(m), None) => format!("{year:04}-{m:02}"),
        _ => format!("{year:04}"),
    })
}

/// AniList's answer to `QUERY` as a node.
pub fn node_of(media: &Value) -> Option<Node> {
    let work = work_of(media)?;
    let edges = media["relations"]["edges"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|e| {
            Some((
                e["relationType"].as_str()?.to_string(),
                work_of(&e["node"])?,
            ))
        })
        .collect();
    Some(Node {
        work,
        source: media["source"].as_str().map(str::to_string),
        episodes: media["episodes"].as_i64(),
        duration: media["duration"].as_i64(),
        edges,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn w(id: i64, format: &str, date: &str) -> Work {
        Work {
            id,
            kind: if format == "MANGA" { "MANGA" } else { "ANIME" }.into(),
            format: Some(format.into()),
            date: Some(date.into()),
            name: format!("#{id}"),
            poster: None,
            minutes: None,
        }
    }

    /// An anime for a test graph: id, format, date, and its edges as
    /// (relation, other id).
    type Spec<'a> = (i64, &'a str, &'a str, &'a [(&'a str, i64)]);

    fn graph(list: &[Spec]) -> HashMap<i64, Node> {
        let works: HashMap<i64, Work> = list
            .iter()
            .map(|(id, f, d, _)| (*id, w(*id, f, d)))
            .collect();
        list.iter()
            .map(|(id, _, _, edges)| {
                let node = Node {
                    work: works[id].clone(),
                    source: Some("MANGA".into()),
                    episodes: None,
                    duration: None,
                    edges: edges
                        .iter()
                        .map(|(r, to)| (r.to_string(), works[to].clone()))
                        .collect(),
                };
                (*id, node)
            })
            .collect()
    }

    fn done(walk: Walk) -> Found {
        match walk {
            Walk::Done(found) => found,
            Walk::Need(ids) => panic!("still needs {ids:?}"),
        }
    }

    #[test]
    fn an_other_ending_joins_two_series_in_one_order() {
        // Steins;Gate (1), its 2012 OVA (2), the 23β episode (3) that is an
        // alternative of 1 and the prequel of Steins;Gate 0 (4).
        let g = graph(&[
            (1, "TV", "2011-04-06", &[("SEQUEL", 2), ("ALTERNATIVE", 3)]),
            (2, "OVA", "2012-02-22", &[("PREQUEL", 1)]),
            (3, "OVA", "2015-06-24", &[("ALTERNATIVE", 1), ("SEQUEL", 4)]),
            (4, "TV", "2018-04-12", &[("PREQUEL", 3)]),
        ]);
        for start in [1, 4] {
            let found = done(walk(start, &g, false));
            let ids: Vec<i64> = found.line.iter().map(|(w, _)| w.id).collect();
            assert_eq!(ids, [1, 2, 3, 4], "from {start}");
        }
        // An alternative telling with no line of its own stays an extra.
        let g = graph(&[
            (1, "TV", "2011-04-06", &[("ALTERNATIVE", 5)]),
            (5, "OVA", "2014-01-01", &[("ALTERNATIVE", 1)]),
        ]);
        let found = done(walk(1, &g, false));
        assert_eq!(found.line.len(), 1);
        assert_eq!(found.extras.len(), 1);
    }

    #[test]
    fn a_loop_of_sequels_is_walked_once() {
        let g = graph(&[
            (1, "TV", "2013-04-07", &[("SEQUEL", 2), ("PREQUEL", 3)]),
            (2, "TV", "2017-04-01", &[("PREQUEL", 1), ("SEQUEL", 3)]),
            (3, "TV", "2019-04-29", &[("PREQUEL", 2), ("SEQUEL", 1)]),
        ]);
        let found = done(walk(2, &g, false));
        let ids: Vec<i64> = found.line.iter().map(|(w, _)| w.id).collect();
        assert_eq!(ids, [1, 2, 3]);
    }

    #[test]
    fn it_asks_for_what_it_has_not_been_given() {
        let g = graph(&[
            (1, "TV", "2013-04-07", &[("SEQUEL", 2)]),
            (2, "TV", "2017-04-01", &[("PREQUEL", 1)]),
        ]);
        let mut partial = g.clone();
        partial.remove(&2);
        assert_eq!(walk(1, &partial, false), Walk::Need(vec![2]));
        // Given up, the stub the edge carried stands in.
        assert_eq!(done(walk(1, &partial, true)).line.len(), 2);
    }

    #[test]
    fn a_side_story_finds_its_franchise_through_its_parent() {
        let g = graph(&[
            (1, "TV", "2013-04-07", &[("SEQUEL", 2), ("SIDE_STORY", 9)]),
            (2, "TV", "2017-04-01", &[("PREQUEL", 1)]),
            (9, "OVA", "2014-12-09", &[("PARENT", 1)]),
        ]);
        let found = done(walk(9, &g, false));
        assert_eq!(found.line.len(), 2);
        assert_eq!(found.extras.len(), 1);
        assert_eq!(found.extras[0].1, Role::Special);
    }

    #[test]
    fn recaps_and_music_are_kept_apart() {
        let g = graph(&[
            (
                1,
                "TV",
                "2013-04-07",
                &[("SUMMARY", 5), ("OTHER", 6), ("SEQUEL", 2)],
            ),
            (2, "MUSIC", "2014-01-01", &[("PREQUEL", 1)]),
            (5, "MOVIE", "2014-11-22", &[]),
            (6, "MUSIC", "2015-01-01", &[]),
        ]);
        let found = done(walk(1, &g, false));
        assert_eq!(found.line.len(), 1, "a music video on the line goes");
        assert_eq!(found.extras.len(), 1);
        assert_eq!(found.extras[0].1, Role::Recap);
    }

    #[test]
    fn adverts_go_and_a_retold_film_is_a_recap() {
        let mut g = graph(&[
            (
                1,
                "TV",
                "2013-04-07",
                &[("ALTERNATIVE", 5), ("SPIN_OFF", 6), ("SPIN_OFF", 7)],
            ),
            (5, "MOVIE", "2014-11-22", &[]),
            (6, "SPECIAL", "2025-01-01", &[]),
            (7, "ONA", "2025-01-01", &[]),
        ]);
        // The edges carry how long each runs: a one-minute clip, a real show.
        for node in g.values_mut() {
            for (_, other) in node.edges.iter_mut() {
                other.minutes = match other.id {
                    6 => Some(1),
                    7 => Some(240),
                    _ => Some(118),
                };
            }
        }
        let found = done(walk(1, &g, false));
        let roles: Vec<(i64, Role)> = found.extras.iter().map(|(w, r, _)| (w.id, *r)).collect();
        assert_eq!(roles, vec![(5, Role::Recap), (7, Role::SpinOff)]);
    }

    #[test]
    fn the_manga_is_a_source_and_an_original_has_none() {
        let mut g = graph(&[
            (
                1,
                "TV",
                "2013-04-07",
                &[("ADAPTATION", 100), ("SOURCE", 101)],
            ),
            (100, "MANGA", "2009-09-09", &[]),
            (101, "MANGA", "2009-09-09", &[]),
        ]);
        assert_eq!(done(walk(1, &g, false)).sources.len(), 2);
        g.get_mut(&1).unwrap().source = Some("ORIGINAL".into());
        let ids: Vec<i64> = done(walk(1, &g, false))
            .sources
            .iter()
            .map(|w| w.id)
            .collect();
        assert_eq!(ids, [101]);
    }

    #[test]
    fn the_walk_stops_at_its_limit() {
        let list: Vec<(i64, String)> = (1..=80)
            .map(|i| (i, format!("2000-01-{:02}", i % 28 + 1)))
            .collect();
        let mut g = HashMap::new();
        for (id, d) in &list {
            let mut edges = vec![];
            if *id > 1 {
                edges.push(("PREQUEL".to_string(), w(id - 1, "TV", d)));
            }
            if *id < 80 {
                edges.push(("SEQUEL".to_string(), w(id + 1, "TV", d)));
            }
            g.insert(
                *id,
                Node {
                    work: w(*id, "TV", d),
                    source: None,
                    episodes: None,
                    duration: None,
                    edges,
                },
            );
        }
        let found = done(walk(1, &g, false));
        assert!(found.capped);
        assert!(found.line.len() <= MOST_STEPS + 1);
    }
}
