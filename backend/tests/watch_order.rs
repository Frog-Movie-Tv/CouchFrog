//! Watch orders, decided again on what the providers said about real titles.
//!
//! Each fixture in `tests/fixtures/watch_order` is one title's answers from
//! TMDB, AniList and Wikidata, recorded with
//! `cargo run --example watch_order_check -- <kind> <id> --record <case>`.
//! Recording again after the providers change is how a case is brought up
//! to date; a rule changed here is checked against every case at once.

use frog::watch_order::decide::{decide, thread, Outcome, Reason, Relation};
use frog::watch_order::facts::Gathered;
use frog::watch_order::{in_order, main_only, up_next, Entry, Order, Role, Shape};

fn case(name: &str) -> (Gathered, Outcome) {
    let path = format!(
        "{}/tests/fixtures/watch_order/{name}.json",
        env!("CARGO_MANIFEST_DIR")
    );
    let raw = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
    let g: Gathered = serde_json::from_str(&raw).unwrap_or_else(|e| panic!("{path}: {e}"));
    let outcome = decide(&g);
    (g, outcome)
}

fn names(entries: &[Entry], role: Role) -> Vec<&str> {
    entries
        .iter()
        .filter(|e| e.role == role)
        .map(|e| e.name.as_str())
        .collect()
}

fn find<'a>(entries: &'a [Entry], name: &str) -> &'a Entry {
    entries
        .iter()
        .find(|e| e.name == name)
        .unwrap_or_else(|| panic!("{name} is not in the order"))
}

#[test]
fn a_standalone_film_has_no_order() {
    let (_, out) = case("standalone-oppenheimer");
    assert_eq!(out.reason, Reason::Standalone);
    assert!(out.franchise.is_none());
    assert!(out.related.is_empty());
}

#[test]
fn a_film_series_is_a_simple_chain() {
    let (_, out) = case("chain-john-wick");
    let f = out.franchise.expect("an order");
    assert_eq!(f.shape, Shape::Chain);
    let mains = names(&f.entries, Role::Main);
    assert!(mains.len() >= 4, "{mains:?}");
    assert_eq!(mains[0], "John Wick");
    assert_eq!(mains[1], "John Wick: Chapter 2");
    assert!(f.entries.iter().all(|e| e.role == Role::Main));
}

#[test]
fn a_film_series_with_a_show_has_it_as_an_extra() {
    let (_, out) = case("extras-dune");
    let f = out.franchise.expect("an order");
    assert_eq!(f.name, "Dune");
    assert_eq!(
        names(&f.entries, Role::Main),
        ["Dune", "Dune: Part Two", "Dune: Part Three"]
    );
    assert_eq!(names(&f.entries, Role::SpinOff), ["Dune: Prophecy"]);
    // The 1984 film and the 2000 miniseries are other tellings, not this one.
    assert!(!f.entries.iter().any(|e| e.year() == Some(1984)));
}

#[test]
fn an_original_leaves_its_remake_and_the_remakes_sequels_out() {
    // Seen from Dune (1984), Dune (2021) is a remake, and Villeneuve's Part
    // Two and Part Three are its line, not the 1984 film's.
    let (_, out) = case("remake-dune-1984");
    if let Some(f) = out.franchise {
        assert_eq!(names(&f.entries, Role::Main), ["Dune"]);
        assert!(!f.entries.iter().any(|e| e.name.starts_with("Dune: Part")));
        assert!(!f.entries.iter().any(|e| e.year() == Some(2021)));
        assert!(!f.entries.iter().any(|e| e.name == "Dune: Prophecy"));
    }
}

#[test]
fn a_series_and_its_spin_offs_are_one_chain_and_a_remake_abroad_is_related() {
    let (_, out) = case("chain-breaking-bad");
    let f = out.franchise.expect("an order");
    assert_eq!(f.shape, Shape::Chain);
    assert_eq!(
        names(&f.entries, Role::Main),
        [
            "Breaking Bad",
            "Better Call Saul",
            "El Camino: A Breaking Bad Movie"
        ]
    );
    assert!(!f.entries.iter().any(|e| e.name == "Metástasis"));
    assert!(out
        .related
        .iter()
        .any(|r| r.name == "Metástasis" && r.relation == Relation::AdaptedAs));
}

#[test]
fn a_universe_gives_its_whole_order_and_the_title_its_thread() {
    let (g, out) = case("universe-hawkeye");
    assert_eq!(out.reason, Reason::Universe);
    let f = out.franchise.expect("an order");
    assert_eq!(f.shape, Shape::Universe);
    assert_eq!(f.name, "Marvel Cinematic Universe");
    assert!(f.entries.len() > 50);
    // Release order is the whole order.
    let release = in_order(&f.entries, Order::Release);
    assert_eq!(f.entries[release[0]].name, "Iron Man");
    // Making-ofs leave; shorts stay as extras.
    assert!(!f
        .entries
        .iter()
        .any(|e| e.name.starts_with("Marvel Studios Assembled")));
    assert_eq!(
        find(&f.entries, "Marvel One-Shot: Item 47").role,
        Role::Special
    );

    let seed = g.seed.tmdb.clone();
    let here = f
        .entries
        .iter()
        .position(|e| e.tmdb_key() == seed)
        .expect("Hawkeye is in it");
    let t = thread(&f.entries, here);
    assert!(!t.nearest);
    let first: Vec<&str> = t
        .watch_first
        .iter()
        .map(|&i| f.entries[i].name.as_str())
        .collect();
    let next: Vec<&str> = t
        .continues_in
        .iter()
        .map(|&i| f.entries[i].name.as_str())
        .collect();
    assert!(first.contains(&"The Avengers"), "{first:?}");
    assert!(first.contains(&"Avengers: Endgame"), "{first:?}");
    assert!(first.len() <= 4);
    assert!(next.contains(&"Echo"), "{next:?}");
    // In release order on the card.
    let places: Vec<usize> = t
        .watch_first
        .iter()
        .map(|&i| f.entries[i].release)
        .collect();
    assert!(places.windows(2).all(|w| w[0] < w[1]));
}

#[test]
fn anime_seasons_are_the_chain_and_ovas_hang_off_it() {
    let (_, out) = case("anime-attack-on-titan");
    let f = out.franchise.expect("an order");
    assert_eq!(f.name, "Attack on Titan");
    let mains = names(&f.entries, Role::Main);
    assert_eq!(mains[0], "Attack on Titan");
    assert!(mains.contains(&"Attack on Titan Season 2"));
    assert!(mains.contains(&"Attack on Titan Final Season Part 2"));
    // The ending runs as long as a film: AniList's "specials", but the story.
    assert!(mains.contains(&"Attack on Titan Final Season THE FINAL CHAPTERS Special 2"));
    assert_eq!(
        find(&f.entries, "Attack on Titan: No Regrets").role,
        Role::Special
    );
    assert_eq!(
        find(&f.entries, "Attack on Titan: Junior High").role,
        Role::SpinOff
    );
    // Seasons of one TMDB show keep their own place on it.
    let s2 = find(&f.entries, "Attack on Titan Season 2");
    assert_eq!(s2.tmdb_id, Some(1429));
    assert!(s2.season.is_some());
    assert_eq!(f.source_material.len(), 1);
    assert_eq!(f.source_material[0].form, "manga");
}

#[test]
fn recaps_are_safe_to_skip() {
    let (_, out) = case("anime-attack-on-titan");
    let f = out.franchise.expect("an order");
    let recaps = names(&f.entries, Role::Recap);
    assert!(
        recaps.contains(&"Attack on Titan ~Chronicle~"),
        "{recaps:?}"
    );
    // Never numbered, never up next.
    let order = in_order(&f.entries, Order::Release);
    let main = main_only(&order, &f.entries);
    assert!(main.iter().all(|&i| f.entries[i].role != Role::Recap));
    let watched: Vec<bool> = f
        .entries
        .iter()
        .map(|e| e.name == "Attack on Titan")
        .collect();
    let next = up_next(&f.entries, &order, &watched).expect("something next");
    assert_eq!(f.entries[next].name, "Attack on Titan Season 2");
}

#[test]
fn a_long_anime_is_one_entry_with_its_films_as_extras() {
    let (_, out) = case("anime-one-piece");
    let f = out.franchise.expect("an order");
    assert_eq!(names(&f.entries, Role::Main), ["ONE PIECE"]);
    assert_eq!(find(&f.entries, "One Piece Film: Red").role, Role::Special);
    // Crossovers through a shared character are other franchises.
    assert!(!f.entries.iter().any(|e| e.name.contains("Dragon Ball")));
    assert!(!f.entries.iter().any(|e| e.name == "Toriko"));
    assert!(f.source_material.iter().any(|s| s.name == "One Piece"));
}

#[test]
fn a_remake_is_never_in_its_originals_order() {
    let (_, out) = case("remake-ghostbusters-2016");
    assert_eq!(out.reason, Reason::Remake);
    assert!(out.franchise.is_none());
    let original = &out.related[0];
    assert_eq!(original.relation, Relation::RemakeOf);
    assert_eq!(original.name, "Ghostbusters");
    assert_eq!(
        original.date.as_deref().and_then(|d| d.get(..4)),
        Some("1984")
    );

    let (_, out) = case("chain-ghostbusters");
    let f = out.franchise.expect("an order");
    assert!(!f.entries.iter().any(|e| e.year() == Some(2016)));
    assert_eq!(
        names(&f.entries, Role::Main),
        [
            "Ghostbusters",
            "Ghostbusters II",
            "Ghostbusters: Afterlife",
            "Ghostbusters: Frozen Empire"
        ]
    );
    // The cartoons are told another way: spin-offs.
    assert_eq!(
        find(&f.entries, "The Real Ghostbusters").role,
        Role::SpinOff
    );
}

#[test]
fn an_anthology_has_no_order() {
    let (_, out) = case("anthology-black-mirror");
    assert_eq!(out.reason, Reason::Anthology);
    assert!(out.franchise.is_none());
}

#[test]
fn an_anthology_based_on_a_film_only_links_to_it() {
    let (_, out) = case("anthology-fargo");
    assert_eq!(out.reason, Reason::Anthology);
    assert!(out.franchise.is_none());
    let film = out
        .related
        .iter()
        .find(|r| r.relation == Relation::BasedOn)
        .expect("Related: Fargo (1996)");
    assert_eq!(film.name, "Fargo");
    assert_eq!(film.kind, "movie");
    assert_eq!(film.date.as_deref().and_then(|d| d.get(..4)), Some("1996"));
}

#[test]
fn a_tangle_of_alternatives_lists_each_anime_once() {
    let (g, out) = case("anime-fate-zero");
    let f = out.franchise.expect("an order");
    let mut ids: Vec<i64> = f.entries.iter().filter_map(|e| e.anilist_id).collect();
    let all = ids.len();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), all, "an anime listed twice");
    let start = g.anilist.as_ref().expect("AniList's").start;
    assert!(
        f.entries
            .iter()
            .any(|e| e.anilist_id == Some(start) && e.role == Role::Main),
        "the one asked about is on the line"
    );
    assert!(f
        .entries
        .iter()
        .any(|e| e.note.as_deref() == Some("Alternative telling")));
}

#[test]
fn a_franchise_released_out_of_story_order_keeps_release_order() {
    let (_, out) = case("anime-monogatari");
    let f = out.franchise.expect("an order");
    let order = in_order(&f.entries, Order::Release);
    let dates: Vec<&str> = order
        .iter()
        .filter_map(|&i| f.entries[i].date.as_deref())
        .collect();
    assert!(dates.windows(2).all(|w| w[0] <= w[1]));
    let mains = names(&f.entries, Role::Main);
    assert_eq!(mains[0], "Bakemonogatari");
    assert!(mains.iter().any(|n| n.starts_with("Kizumonogatari")));
    // No story order is made up where nobody gave one.
    assert!(!f.has_story_order());
    assert!(!f.source_material.is_empty());
}

#[test]
fn a_studio_list_of_films_is_no_watch_order() {
    // Wikidata files every Pixar film under one series, its list of Pixar
    // films. That is a list, not a story.
    let (_, out) = case("chain-monsters-inc");
    let f = out.franchise.expect("an order");
    assert_eq!(f.shape, Shape::Chain);
    assert_eq!(f.name, "Monsters, Inc.");
    let all: Vec<&str> = f.entries.iter().map(|e| e.name.as_str()).collect();
    assert!(all.contains(&"Monsters, Inc."), "{all:?}");
    assert!(all.contains(&"Monsters University"), "{all:?}");
    for other in ["Toy Story", "Finding Nemo", "Cars", "Up"] {
        assert!(!all.contains(&other), "{other} is in it: {all:?}");
    }
}

#[test]
fn a_studios_line_of_films_is_no_franchise() {
    // Wikidata files every Pixar film in one series beside Toy Story's own.
    let (_, out) = case("chain-toy-story");
    let f = out.franchise.expect("an order");
    let all: Vec<&str> = f.entries.iter().map(|e| e.name.as_str()).collect();
    assert!(all.contains(&"Toy Story 4"), "{all:?}");
    for other in ["A Bug's Life", "Monsters, Inc.", "Coco"] {
        assert!(!all.contains(&other), "{other} in {all:?}");
    }
    // Its shorts are extras, never numbered.
    assert_eq!(find(&f.entries, "Small Fry").role, Role::Special);
}

#[test]
fn a_reboots_own_line_is_no_remake() {
    // A wider series brings in the 1977 TV film of the same name.
    let (_, out) = case("chain-spider-man-2002");
    assert_eq!(out.reason, Reason::Chain);
    let f = out.franchise.expect("an order");
    assert_eq!(
        names(&f.entries, Role::Main),
        ["Spider-Man", "Spider-Man 2", "Spider-Man 3"]
    );
}

#[test]
fn a_small_franchise_holds_its_shows_and_no_parody() {
    let (_, out) = case("franchise-walking-dead");
    let f = out.franchise.expect("an order");
    let all: Vec<&str> = f.entries.iter().map(|e| e.name.as_str()).collect();
    for show in [
        "Fear the Walking Dead",
        "The Walking Dead: Dead City",
        "The Walking Dead: Daryl Dixon",
    ] {
        assert!(all.contains(&show), "{show} missing from {all:?}");
    }
    assert!(!all.contains(&"Talking Dead"), "{all:?}");
    assert!(
        out.related.iter().all(|r| !r.name.contains("Parody")),
        "{:?}",
        out.related
    );
}

#[test]
fn a_revival_of_one_name_carries_the_show_on() {
    let (_, out) = case("revival-doctor-who");
    let f = out.franchise.expect("an order");
    assert_eq!(f.entries.len(), 2);
    assert!(f.entries.iter().all(|e| e.name == "Doctor Who"));
}
