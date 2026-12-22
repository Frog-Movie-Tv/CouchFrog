//! From what the providers said to what the page shows: no order, a chain,
//! a chain with extras, or a universe and the title's thread through it.
//! Pure, and each case is tested on recorded answers (`tests/watch_order.rs`).

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};

use super::facts::{shared_characters, Gathered, Screen, WdItem};
use super::relations::{self, Walk};
use super::{arrange, common_name, Entry, Form, Franchise, Origin, Role, Shape, SourceWork};

/// A universe has at least this many titles; fewer is a franchise like any
/// other, whose order comes from its sequels. Gilligan's three and Fargo's
/// two are no universe; the MCU's seventy are.
pub const UNIVERSE_MIN: usize = 12;

/// A Wikidata series (P179) bigger than this is a universe's, not a chain.
const SERIES_MOST: usize = 30;

/// A film or show a title is related to without being in its order.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RelatedWork {
    pub relation: Relation,
    pub kind: String,
    pub tmdb_id: i64,
    pub name: String,
    pub date: Option<String>,
    pub poster_path: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Relation {
    /// The title is based on it (P144), outside its franchise.
    BasedOn,
    /// It is based on the title (P4969), outside its franchise.
    AdaptedAs,
    /// The title is a remake or reboot of it: an earlier work of the same
    /// name and kind in the same franchise.
    RemakeOf,
}

/// Why it came out as it did, for the tests and the log.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reason {
    /// A manga or book: only ever a source.
    Reading,
    /// An anime AniList does not know: AniList alone decides an anime.
    Unmapped,
    Anthology,
    Remake,
    /// Nothing to put in order.
    Standalone,
    Chain,
    Universe,
}

#[derive(Debug, Clone)]
pub struct Outcome {
    pub franchise: Option<Franchise>,
    pub related: Vec<RelatedWork>,
    pub reason: Reason,
    /// A walk stopped at its limit: logged for someone to look at.
    pub capped: bool,
    /// The universe it is, when it is one (`wikidata:Q642878`).
    pub universe: Option<String>,
}

impl Outcome {
    fn none(reason: Reason, related: Vec<RelatedWork>) -> Self {
        Outcome {
            franchise: None,
            related,
            reason,
            capped: false,
            universe: None,
        }
    }
}

pub fn decide(g: &Gathered) -> Outcome {
    match g.seed.kind.as_str() {
        "manga" | "book" | "comic" => Outcome::none(Reason::Reading, Vec::new()),
        _ if g.seed.anime => anime(g),
        _ => screen(g),
    }
}

/// An anime: AniList's relations, nothing else.
fn anime(g: &Gathered) -> Outcome {
    let Some(facts) = &g.anilist else {
        return Outcome::none(Reason::Unmapped, Vec::new());
    };
    let Walk::Done(found) = relations::walk(facts.start, &facts.nodes, true) else {
        return Outcome::none(Reason::Unmapped, Vec::new());
    };
    let entry = |w: &relations::Work, role: Role, note: Option<&str>| {
        let place = facts.places.get(&w.id);
        let episodes = facts.nodes.get(&w.id).and_then(|n| n.episodes);
        let (kind, tmdb_id, season, range) = match place {
            Some(p) => {
                let from = p.offset.unwrap_or(0) + 1;
                let range = episodes.map(|n| (from, from + n - 1));
                (p.kind.clone(), Some(p.tmdb_id), p.season, range)
            }
            None => (
                if w.format.as_deref() == Some("MOVIE") {
                    "movie"
                } else {
                    "tv"
                }
                .to_string(),
                None,
                None,
                None,
            ),
        };
        Entry {
            kind,
            tmdb_id,
            anilist_id: Some(w.id),
            // A season only means something on a show split into seasons.
            season: season.filter(|s| *s > 0),
            episodes: range.filter(|_| season.is_some_and(|s| s > 0)),
            name: w.name.clone(),
            poster_path: w.poster.clone(),
            date: w.date.clone(),
            form: Form::of_anilist(w.format.as_deref()),
            role,
            release: 0,
            story: None,
            note: note.map(str::to_string),
            characters: Vec::new(),
            followed_by: Vec::new(),
        }
    };
    let mut entries: Vec<Entry> = found
        .line
        .iter()
        .map(|(w, role)| entry(w, *role, None))
        .collect();
    entries.extend(
        found
            .extras
            .iter()
            .map(|(w, role, note)| entry(w, *role, *note)),
    );
    let mains: Vec<&str> = found
        .line
        .iter()
        .filter(|(_, r)| r.is_main())
        .map(|(w, _)| w.name.as_str())
        .collect();
    let name = common_name(&mains).unwrap_or_else(|| g.seed.name.clone());
    // The work that carries the franchise's name first: One Piece's manga
    // before Romance Dawn, the one-shot it grew from.
    let named = name_key(&name);
    let mut sources: Vec<&relations::Work> = found.sources.iter().collect();
    sources.sort_by_key(|w| !name_key(&w.name).contains(&named));
    let source_material = sources
        .into_iter()
        .map(|w| SourceWork {
            name: w.name.clone(),
            form: match w.format.as_deref() {
                Some("NOVEL") => "light novel",
                _ => "manga",
            }
            .to_string(),
            year: w.date.as_deref().and_then(|d| d.get(..4)?.parse().ok()),
            anilist_id: Some(w.id),
            openlibrary_id: None,
        })
        .collect();
    let franchise = Franchise {
        name,
        origin: Origin::AniList,
        shape: Shape::Chain,
        entries: arrange(entries),
        source_material,
    };
    let reason = if franchise.is_franchise() {
        Reason::Chain
    } else {
        Reason::Standalone
    };
    Outcome {
        franchise: franchise.is_franchise().then_some(franchise),
        related: Vec::new(),
        reason,
        capped: found.capped,
        universe: None,
    }
}

/// A name as two titles are compared for being remakes of each other.
fn name_key(name: &str) -> String {
    crate::text::words(name).join(" ")
}

fn wd<'a>(g: &'a Gathered, key: &str) -> Option<&'a WdItem> {
    g.wikidata.iter().find(|w| w.tmdb.as_deref() == Some(key))
}

fn is_anthology(g: &Gathered) -> bool {
    let tagged = |words: &[String]| words.iter().any(|w| w.contains("anthology"));
    let seed = g.seed.tmdb.as_deref();
    seed.and_then(|k| g.screens.get(k))
        .is_some_and(|s| tagged(&s.keywords))
        || seed
            .and_then(|k| wd(g, k))
            .is_some_and(|w| tagged(&w.types))
}

/// Whether two works share a Wikidata media franchise: what makes a work
/// based on another a spin-off rather than a remake or a retelling.
fn same_franchise(a: Option<&WdItem>, b: Option<&WdItem>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => a.franchises.iter().any(|f| b.franchises.contains(f)),
        _ => false,
    }
}

/// Whether a Wikidata series (P179) is a list rather than one story: two of
/// its members belong to media franchises with nothing in common. A
/// studio's films are filed that way ("list of Pixar films" holds Toy Story
/// and Monsters, Inc.), and taken as a chain they made every Pixar film one
/// watch order.
fn is_a_list(g: &Gathered, series: &str) -> bool {
    let named: Vec<&WdItem> = g
        .wikidata
        .iter()
        .filter(|w| !w.franchises.is_empty() && w.series.iter().any(|s| s == series))
        .collect();
    named
        .iter()
        .any(|a| named.iter().any(|b| !same_franchise(Some(a), Some(b))))
}

/// An earlier work of the same name and kind among `keys`: what `key` is a
/// remake or reboot of.
fn original_of<'a>(g: &'a Gathered, key: &str, keys: &[String]) -> Option<&'a Screen> {
    let this = g.screens.get(key)?;
    let name = name_key(&this.name);
    let day = this.date.clone()?;
    // A show Wikidata says follows one of its name carries it on (Doctor Who
    // of 2024 after that of 2005): a continuation, not a remake. Films of
    // one name stay remakes, sequence or not (Ghostbusters, 2016).
    let continues = |other: &str| {
        this.kind == "tv"
            && wd(g, key).is_some_and(|w| {
                w.follows
                    .iter()
                    .chain(&w.followed_by)
                    .any(|l| l.tmdb.as_deref() == Some(other))
            })
    };
    keys.iter()
        .filter(|k| k.as_str() != key && !continues(k))
        .filter_map(|k| g.screens.get(k))
        .filter(|s| s.kind == this.kind && name_key(&s.name) == name)
        .filter(|s| s.date.as_ref().is_some_and(|d| *d < day))
        .min_by(|a, b| a.date.cmp(&b.date))
}

fn related_of(g: &Gathered, screen: &Screen, relation: Relation) -> RelatedWork {
    RelatedWork {
        relation,
        kind: screen.kind.clone(),
        tmdb_id: screen.tmdb_id,
        name: screen.name.clone(),
        date: screen.date.clone(),
        poster_path: screen.poster_path.clone().or_else(|| {
            g.screens
                .get(&screen.key())
                .and_then(|s| s.poster_path.clone())
        }),
    }
}

/// A film or a show that is no anime.
fn screen(g: &Gathered) -> Outcome {
    let Some(seed) = g.seed.tmdb.clone() else {
        return Outcome::none(Reason::Standalone, Vec::new());
    };
    let seed_wd = wd(g, &seed);

    // Everything the title is linked to that could be in its order, before
    // anything is ruled out.
    let push = |k: &str, list: &mut Vec<String>| {
        if !list.iter().any(|x| x == k) {
            list.push(k.to_string());
        }
    };

    // The chain: TMDB's collection, Wikidata's follows and followed by, and
    // the members of the title's Wikidata series, walked from the title.
    let mut chain: Vec<String> = vec![seed.clone()];
    if let Some(c) = &g.collection {
        for k in &c.parts {
            push(k, &mut chain);
        }
    }
    let series: Vec<&String> = seed_wd
        .map(|w| w.series.iter().collect())
        .unwrap_or_default();
    let series_size = |s: &String| g.wikidata.iter().filter(|w| w.series.contains(s)).count();
    let mut capped = false;
    let mut i = 0;
    while i < chain.len() {
        if chain.len() > relations::MOST_NODES {
            capped = true;
            break;
        }
        if let Some(item) = wd(g, &chain[i]) {
            for l in item.follows.iter().chain(&item.followed_by) {
                if let Some(k) = &l.tmdb {
                    push(k, &mut chain);
                }
            }
        }
        i += 1;
    }
    // A studio's line is filed as a series too (Pixar's films, Q2732470):
    // when the title names a media franchise, a series counts only if at
    // least half of its members share one, so A Bug's Life is not Toy Story.
    let seed_franchises: Vec<&String> = seed_wd
        .map(|w| w.franchises.iter().collect())
        .unwrap_or_default();
    let a_line = |s: &String| {
        if seed_franchises.is_empty() {
            return false;
        }
        let members: Vec<_> = g.wikidata.iter().filter(|w| w.series.contains(s)).collect();
        let shared = members
            .iter()
            .filter(|w| w.franchises.iter().any(|f| seed_franchises.contains(&f)))
            .count();
        shared * 2 < members.len()
    };
    // A title whose TMDB collection is a line of its own (Raimi's
    // Spider-Man) is no remake of an earlier work that only a wider series
    // brings in (the 1977 TV film): that series is left out of its order.
    let own_line = g
        .collection
        .as_ref()
        .is_some_and(|c| c.parts.len() >= 2 && c.parts.contains(&seed));
    for s in series {
        if series_size(s) > SERIES_MOST || is_a_list(g, s) || a_line(s) {
            continue;
        }
        let mut wider = chain.clone();
        for item in g.wikidata.iter().filter(|w| w.series.contains(s)) {
            if let Some(k) = &item.tmdb {
                push(k, &mut wider);
            }
        }
        if own_line
            && original_of(g, &seed, &chain).is_none()
            && original_of(g, &seed, &wider).is_some()
        {
            continue;
        }
        chain = wider;
    }
    // Spin-offs: works based on a member, or made from one, that share its
    // media franchise. Without the franchise it is a retelling, a remake in
    // another country (Breaking Bad's Metástasis): a Related link at most.
    let mut spun: Vec<String> = Vec::new();
    for k in chain.clone() {
        let item = wd(g, &k);
        for l in item
            .map(|w| w.based_on.iter().chain(&w.derivatives).collect::<Vec<_>>())
            .unwrap_or_default()
        {
            let Some(other) = &l.tmdb else { continue };
            if same_franchise(item, wd(g, other)) {
                push(other, &mut spun);
            }
        }
    }
    // And the other way: a work that names a member as what it is based on.
    for item in &g.wikidata {
        let Some(k) = &item.tmdb else { continue };
        if chain.contains(k) {
            continue;
        }
        let from_member = item.based_on.iter().any(|l| {
            l.tmdb
                .as_ref()
                .is_some_and(|t| chain.contains(t) && same_franchise(Some(item), wd(g, t)))
        });
        if from_member {
            push(k, &mut spun);
        }
    }
    // What a world or a franchise alone brings in, with no sequel or source
    // naming it: a spin-off when it is another kind than the title (Dune:
    // Prophecy, a show, beside the films).
    let mut by_franchise: Vec<String> = Vec::new();
    // A world too small to be a universe is a franchise: the shows set in
    // it join the chain (House of the Dragon beside Game of Thrones), each a
    // spin-off when told another way.
    for u in g
        .universes
        .iter()
        .filter(|u| u.members.len() < UNIVERSE_MIN && u.members.contains(&seed))
    {
        for k in &u.members {
            if !chain.contains(k) {
                if !spun.contains(k) {
                    by_franchise.push(k.clone());
                }
                push(k, &mut spun);
            }
        }
    }
    // A franchise too small to be a universe holds the shows made in it
    // even when none names another (The Walking Dead's Daryl Dixon and Dead
    // City, from the comic): each joins, when it is worth listing.
    if let Some(item) = seed_wd {
        let shared = |w: &WdItem| w.franchises.iter().any(|f| item.franchises.contains(f));
        let members: Vec<&String> = g
            .wikidata
            .iter()
            .filter(|w| shared(w))
            .filter_map(|w| w.tmdb.as_ref())
            .collect();
        // Only what came after the chain began: an earlier work of the
        // franchise is another telling of the book (Dune, 1984).
        let began = chain
            .iter()
            .chain(&spun)
            .filter_map(|k| g.screens.get(k)?.date.clone())
            .min();
        let later = |s: &Screen| match (&s.date, &began) {
            (Some(d), Some(b)) => d >= b,
            _ => false,
        };
        if members.len() < UNIVERSE_MIN {
            for k in members {
                if !chain.contains(k) && !spun.contains(k) {
                    by_franchise.push(k.clone());
                }
                if g.screens
                    .get(k)
                    .is_some_and(|s| s.listable && !s.documentary && later(s))
                {
                    push(k, &mut spun);
                }
            }
        }
    }
    for k in &spun {
        push(k, &mut chain);
    }

    // Related: what the title is based on, or was made into, on screen,
    // that is not in its franchise.
    let mut related: Vec<RelatedWork> = Vec::new();
    if let Some(item) = seed_wd {
        for (list, relation) in [
            (&item.based_on, Relation::BasedOn),
            (&item.derivatives, Relation::AdaptedAs),
        ] {
            for l in list {
                let Some(k) = &l.tmdb else { continue };
                if chain.contains(k) {
                    continue;
                }
                // Only what is worth listing anywhere: a pornographic
                // parody is "based on" its show too.
                if let Some(s) = g.screens.get(k).filter(|s| s.listable) {
                    if !related
                        .iter()
                        .any(|r| r.tmdb_id == s.tmdb_id && r.kind == s.kind)
                    {
                        related.push(related_of(g, s, relation));
                    }
                }
            }
        }
    }

    // An anthology's seasons tell stories of their own: no order, ever.
    if is_anthology(g) {
        return Outcome::none(Reason::Anthology, related);
    }

    // A remake or reboot is never in its original's order.
    if let Some(original) = original_of(g, &seed, &chain) {
        let mut related = related;
        related.insert(0, related_of(g, original, Relation::RemakeOf));
        return Outcome::none(Reason::Remake, related);
    }

    // A universe: all of it, in release order.
    let universe = g
        .universes
        .iter()
        .filter(|u| u.members.len() >= UNIVERSE_MIN && u.members.contains(&seed))
        .max_by_key(|u| u.members.len());
    if let Some(u) = universe {
        let entries: Vec<Entry> = u
            .members
            .iter()
            .filter_map(|k| g.screens.get(k))
            .filter(|s| s.key() == seed || (s.listable && !s.documentary))
            .map(|s| {
                let mut e = screen_entry(g, s, if s.short { Role::Special } else { Role::Main });
                if s.short {
                    e.note = Some("Short".into());
                }
                e
            })
            .collect();
        let franchise = Franchise {
            name: u.name.clone(),
            origin: if u.key.starts_with("wikidata:") {
                Origin::Wikidata
            } else {
                Origin::Tmdb
            },
            shape: Shape::Universe,
            entries: arrange(entries),
            source_material: Vec::new(),
        };
        return Outcome {
            franchise: Some(franchise),
            related,
            reason: Reason::Universe,
            capped,
            universe: Some(u.key.clone()),
        };
    }

    // A chain. Shows TMDB has by the collection's name join it as extras,
    // unless they began first: then the franchise began as a show.
    let seed_animated = g.screens.get(&seed).is_some_and(|s| s.animated);
    let seed_kind = g.screens.get(&seed).map(|s| s.kind.as_str());
    // Remakes within it: Ghostbusters (2016) stands in Wikidata's sequence
    // between Ghostbusters II and Afterlife. A series a remake is in and the
    // title is not is the remake's line, not the original's: seen from Dune
    // (1984), Dune (2021) is a remake, and Part Two and Part Three, of
    // Villeneuve's series, go with it. Wikidata's follows cannot say this:
    // it has Afterlife follow the 2016 film.
    let remakes: Vec<&String> = chain
        .iter()
        .filter(|k| **k != seed && original_of(g, k, &chain).is_some())
        .collect();
    let their_series: Vec<&String> = remakes
        .iter()
        .filter_map(|r| wd(g, r))
        .flat_map(|w| &w.series)
        .filter(|s| !seed_wd.is_some_and(|sw| sw.series.contains(*s)))
        .collect();
    // What only the world or the franchise brought in after the first remake
    // came is the remake's too: Dune: Prophecy is not the 1984 film's.
    let first_remake = remakes
        .iter()
        .filter_map(|k| g.screens.get(*k)?.date.clone())
        .min();
    let after_remake = |k: &String| {
        by_franchise.contains(k)
            && match (
                g.screens.get(k).and_then(|s| s.date.as_ref()),
                &first_remake,
            ) {
                (Some(d), Some(r)) => d >= r,
                _ => false,
            }
    };
    let remade: Vec<&String> = chain
        .iter()
        .filter(|k| {
            remakes.contains(k)
                || (**k != seed
                    && (after_remake(k)
                        || wd(g, k)
                            .is_some_and(|w| w.series.iter().any(|s| their_series.contains(&s)))))
        })
        .collect();
    let mut entries: Vec<Entry> = Vec::new();
    for k in &chain {
        if remade.contains(&k) || (*k != seed && original_of(g, k, &chain).is_some()) {
            continue;
        }
        if let Some(s) = g.screens.get(k) {
            if s.documentary && *k != seed {
                continue;
            }
            // A spin-off told another way (the cartoons of Ghostbusters) is
            // an extra; one told the same way (Better Call Saul, El Camino)
            // carries the story on.
            let role = if s.short && *k != seed {
                // A short (Doc Brown Saves the World, a ride's film) is an
                // extra of the chain, never a numbered part of it.
                Role::Special
            } else if (spun.contains(k) && s.animated != seed_animated)
                || (by_franchise.contains(k) && Some(s.kind.as_str()) != seed_kind)
            {
                // Told another way (the cartoons of Ghostbusters), or a show
                // the franchise alone brings beside films (Dune: Prophecy).
                Role::SpinOff
            } else {
                Role::Main
            };
            let mut e = screen_entry(g, s, role);
            if role == Role::Special {
                e.note = Some("Short".into());
            }
            entries.push(e);
        }
    }
    let first = entries.iter().filter_map(|e| e.date.clone()).min();
    for k in &g.named_shows {
        if chain.contains(k) {
            continue;
        }
        let Some(s) = g.screens.get(k) else { continue };
        let earlier = match (&s.date, &first) {
            (Some(d), Some(f)) => d.get(..4) <= f.get(..4),
            _ => false,
        };
        let role = if earlier { Role::Main } else { Role::SpinOff };
        entries.push(screen_entry(g, s, role));
    }
    let wikidata = chain.len() > 1 + g.collection.as_ref().map_or(0, |c| c.parts.len());
    let name = g
        .collection
        .as_ref()
        .map(|c| collection_name(&c.name))
        .or_else(|| {
            let mut mains: Vec<&Entry> = entries.iter().filter(|e| e.role.is_main()).collect();
            mains.sort_by(|a, b| a.date.cmp(&b.date));
            let names: Vec<&str> = mains.iter().map(|e| e.name.as_str()).collect();
            common_name(&names)
        })
        .unwrap_or_else(|| g.seed.name.clone());
    let franchise = Franchise {
        name,
        origin: if wikidata {
            Origin::Wikidata
        } else {
            Origin::Tmdb
        },
        shape: Shape::Chain,
        entries: arrange(entries),
        source_material: Vec::new(),
    };
    if !franchise.is_franchise() {
        return Outcome {
            franchise: None,
            related,
            reason: Reason::Standalone,
            capped,
            universe: None,
        };
    }
    Outcome {
        franchise: Some(franchise),
        related,
        reason: Reason::Chain,
        capped,
        universe: None,
    }
}

/// A TMDB collection's name as the franchise is called: "Dune Collection" is
/// Dune.
fn collection_name(name: &str) -> String {
    name.trim()
        .strip_suffix(" Collection")
        .unwrap_or(name.trim())
        .to_string()
}

fn screen_entry(g: &Gathered, s: &Screen, role: Role) -> Entry {
    let followed_by = wd(g, &s.key())
        .map(|w| {
            w.followed_by
                .iter()
                .filter_map(|l| l.tmdb.clone())
                .collect()
        })
        .unwrap_or_default();
    Entry {
        kind: s.kind.clone(),
        tmdb_id: Some(s.tmdb_id),
        anilist_id: None,
        season: None,
        episodes: None,
        name: s.name.clone(),
        poster_path: s.poster_path.clone(),
        date: s.date.clone(),
        form: Form::of_kind(&s.kind),
        role,
        release: 0,
        story: None,
        note: None,
        characters: s.characters.clone(),
        followed_by,
    }
}

/// A title's own way through a universe.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Thread {
    /// Earlier titles that share its characters, most shared first, then
    /// shown in release order.
    pub watch_first: Vec<usize>,
    /// Later ones, and what Wikidata says follows it.
    pub continues_in: Vec<usize>,
    /// Nothing was shared: these are only its neighbours in release order.
    pub nearest: bool,
}

/// How many titles each side of a thread shows.
const THREAD_BEFORE: usize = 4;
const THREAD_AFTER: usize = 4;

pub fn thread(entries: &[Entry], current: usize) -> Thread {
    let here = &entries[current];
    let score = |i: usize| shared_characters(&here.characters, &entries[i].characters);
    let mut before: Vec<(usize, usize)> = Vec::new();
    let mut after: Vec<(usize, usize)> = Vec::new();
    for (i, e) in entries.iter().enumerate() {
        // Shorts and specials are no step of a story.
        if i == current || !e.role.is_main() {
            continue;
        }
        let shared = score(i);
        if shared == 0 {
            continue;
        }
        if e.release < here.release {
            before.push((i, shared));
        } else {
            after.push((i, shared));
        }
    }
    // Most shared first; of those alike, the nearest in time.
    before.sort_by(|a, b| {
        b.1.cmp(&a.1)
            .then(entries[b.0].release.cmp(&entries[a.0].release))
    });
    after.sort_by(|a, b| {
        b.1.cmp(&a.1)
            .then(entries[a.0].release.cmp(&entries[b.0].release))
    });
    let mut watch_first: Vec<usize> = before
        .into_iter()
        .take(THREAD_BEFORE)
        .map(|(i, _)| i)
        .collect();
    let next: HashSet<&String> = here.followed_by.iter().collect();
    let mut continues_in: Vec<usize> = entries
        .iter()
        .enumerate()
        .filter(|(_, e)| e.tmdb_key().is_some_and(|k| next.contains(&k)))
        .map(|(i, _)| i)
        .collect();
    for (i, _) in after {
        if continues_in.len() >= THREAD_AFTER {
            break;
        }
        if !continues_in.contains(&i) {
            continues_in.push(i);
        }
    }
    let by_release = |list: &mut Vec<usize>| list.sort_by_key(|&i| entries[i].release);
    by_release(&mut watch_first);
    by_release(&mut continues_in);
    if watch_first.is_empty() && continues_in.is_empty() {
        let mut order: Vec<usize> = (0..entries.len()).collect();
        order.sort_by_key(|&i| entries[i].release);
        let at = order.iter().position(|&i| i == current).unwrap_or(0);
        return Thread {
            watch_first: order[at.saturating_sub(2)..at].to_vec(),
            continues_in: order.get(at + 1).copied().into_iter().collect(),
            nearest: true,
        };
    }
    Thread {
        watch_first,
        continues_in,
        nearest: false,
    }
}

/// A fix to a worked-out order, by hand (`watch_order_override`).
#[derive(Debug, Clone, PartialEq)]
pub struct Override {
    /// `tmdb:movie/43074` or `anilist:16498`.
    pub title_ref: String,
    /// `leave-out`, a role (`main`, `spin-off`, `special`, `recap`) or `story`.
    pub action: String,
    pub place: Option<i64>,
    pub note: Option<String>,
    /// Where it applies: a universe's key (`wikidata:Q642878`), so a title
    /// can be left out of the MCU without leaving its own order; everywhere
    /// when empty.
    pub scope: Option<String>,
}

/// The refs an entry answers to.
pub fn entry_refs(e: &Entry) -> Vec<String> {
    let mut refs = Vec::new();
    if let Some(k) = e.tmdb_key() {
        refs.push(format!("tmdb:{k}"));
    }
    if let Some(id) = e.anilist_id {
        refs.push(format!("anilist:{id}"));
    }
    refs
}

/// Hand-made fixes over whatever the providers said: they always win.
pub fn apply_overrides(mut outcome: Outcome, overrides: &[Override]) -> Outcome {
    let Some(mut franchise) = outcome.franchise.take() else {
        return outcome;
    };
    let fixes: HashMap<&str, Vec<&Override>> =
        overrides.iter().fold(HashMap::new(), |mut map, o| {
            map.entry(o.title_ref.as_str()).or_default().push(o);
            map
        });
    let mut kept = Vec::with_capacity(franchise.entries.len());
    'entries: for mut e in franchise.entries {
        for r in entry_refs(&e) {
            for o in fixes.get(r.as_str()).into_iter().flatten() {
                if o.scope.is_some() && o.scope.as_deref() != outcome.universe.as_deref() {
                    continue;
                }
                match o.action.as_str() {
                    "leave-out" => continue 'entries,
                    "main" => e.role = Role::Main,
                    "spin-off" => e.role = Role::SpinOff,
                    "special" => e.role = Role::Special,
                    "recap" => e.role = Role::Recap,
                    "story" => e.story = o.place.map(|p| p.max(1) as usize),
                    _ => {}
                }
                if o.note.is_some() {
                    e.note = o.note.clone();
                }
            }
        }
        kept.push(e);
    }
    franchise.entries = arrange(kept);
    if franchise.is_franchise() {
        outcome.franchise = Some(franchise);
    } else {
        outcome.reason = Reason::Standalone;
    }
    outcome
}

#[cfg(test)]
mod tests {
    use super::*;

    fn e(name: &str, release: usize, characters: &[&str]) -> Entry {
        Entry {
            kind: "movie".into(),
            tmdb_id: Some(release as i64),
            anilist_id: None,
            season: None,
            episodes: None,
            name: name.into(),
            poster_path: None,
            date: Some(format!("{}-01-01", 2000 + release)),
            form: Form::Film,
            role: Role::Main,
            release,
            story: None,
            note: None,
            characters: characters.iter().map(|c| c.to_string()).collect(),
            followed_by: Vec::new(),
        }
    }

    #[test]
    fn a_thread_follows_shared_characters_and_falls_back_to_neighbours() {
        let entries = vec![
            e("A", 1, &["clint barton|hawkeye"]),
            e("B", 2, &["thor"]),
            e("C", 3, &["clint barton", "natasha romanoff"]),
            e("Here", 4, &["clint barton|hawkeye", "natasha romanoff"]),
            e("D", 5, &["thor"]),
            e("E", 6, &["natasha romanoff"]),
        ];
        let t = thread(&entries, 3);
        assert_eq!(t.watch_first, [0, 2]);
        assert_eq!(t.continues_in, [5]);
        assert!(!t.nearest);

        let alone = thread(&entries, 1);
        assert_eq!(alone.continues_in, [4], "Thor goes on in D");
        let lonely = vec![
            e("A", 1, &[]),
            e("B", 2, &[]),
            e("C", 3, &[]),
            e("D", 4, &[]),
        ];
        let t = thread(&lonely, 2);
        assert!(t.nearest);
        assert_eq!(t.watch_first, [0, 1]);
        assert_eq!(t.continues_in, [3]);
    }

    #[test]
    fn an_override_beats_what_the_providers_said() {
        let franchise = Franchise {
            name: "X".into(),
            origin: Origin::Tmdb,
            shape: Shape::Chain,
            entries: arrange(vec![e("A", 1, &[]), e("B", 2, &[]), e("C", 3, &[])]),
            source_material: Vec::new(),
        };
        let outcome = Outcome {
            franchise: Some(franchise),
            related: Vec::new(),
            reason: Reason::Chain,
            capped: false,
            universe: None,
        };
        let fixed = apply_overrides(
            outcome,
            &[
                Override {
                    title_ref: "tmdb:movie/2".into(),
                    action: "leave-out".into(),
                    place: None,
                    note: None,
                    scope: None,
                },
                Override {
                    title_ref: "tmdb:movie/3".into(),
                    action: "spin-off".into(),
                    place: None,
                    note: Some("Set years later".into()),
                    scope: None,
                },
            ],
        );
        let f = fixed.franchise.unwrap();
        assert_eq!(f.entries.len(), 2);
        assert_eq!(f.entries[1].role, Role::SpinOff);
        assert_eq!(f.entries[1].note.as_deref(), Some("Set years later"));
    }

    #[test]
    fn a_scoped_leave_out_holds_only_in_its_universe() {
        let outcome = |universe: Option<&str>| Outcome {
            franchise: Some(Franchise {
                name: "X".into(),
                origin: Origin::Tmdb,
                shape: Shape::Chain,
                entries: arrange(vec![e("A", 1, &[]), e("B", 2, &[]), e("C", 3, &[])]),
                source_material: Vec::new(),
            }),
            related: Vec::new(),
            reason: Reason::Chain,
            capped: false,
            universe: universe.map(str::to_string),
        };
        let out = [Override {
            title_ref: "tmdb:movie/2".into(),
            action: "leave-out".into(),
            place: None,
            note: None,
            scope: Some("wikidata:Q642878".into()),
        }];
        let inside = apply_overrides(outcome(Some("wikidata:Q642878")), &out);
        assert_eq!(inside.franchise.unwrap().entries.len(), 2);
        let elsewhere = apply_overrides(outcome(None), &out);
        assert_eq!(elsewhere.franchise.unwrap().entries.len(), 3);
    }
}
