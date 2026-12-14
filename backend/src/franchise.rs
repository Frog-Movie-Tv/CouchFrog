//! A franchise across films and shows.
//!
//! TMDB groups films into collections ("Demon Slayer: Kimetsu no Yaiba
//! Collection") and never puts a show in one, though the show is often where
//! the franchise began. Frog joins them by name: a show belongs to a
//! collection when its name is the collection's without TMDB's word
//! "Collection", or starts with it as a title does before a subtitle. A show
//! page finds its collection the same way. Names only ever add shows to a
//! collection TMDB made, and a name is never enough on its own: the show must
//! also come from where the films do (`kin`). Dark, the German series, shares
//! its name with a Japanese collection of two 2011 films.

use serde_json::Value;

use crate::state::AppState;
use crate::text;
use crate::tmdb::models::SearchItem;

/// A collection's name as the franchise is called, folded for comparing.
pub fn franchise_of(collection: &str) -> String {
    let folded = text::fold(collection);
    let trimmed = folded.trim();
    trimmed
        .strip_suffix(" collection")
        .unwrap_or(trimmed)
        .trim()
        .to_string()
}

/// Whether a show of this name is part of the franchise: the same name, or
/// that name and then a subtitle ("Attack on Titan: The Final Season").
pub fn belongs(show: &str, franchise: &str) -> bool {
    let show = text::fold(show);
    let show = show.trim();
    if franchise.chars().count() < 3 {
        return false;
    }
    match show.strip_prefix(franchise) {
        Some("") => true,
        Some(rest) => rest.starts_with(':') || rest.starts_with(" -") || rest.starts_with(" –"),
        None => false,
    }
}

/// The shows TMDB has under a franchise's name that are kin to its films.
pub async fn shows_of(state: &AppState, collection_name: &str, films: &[Value]) -> Vec<SearchItem> {
    let franchise = franchise_of(collection_name);
    let Ok(raw) = state.tmdb.search_named("tv", &franchise).await else {
        return Vec::new();
    };
    raw["results"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|v| {
            v["name"].as_str().is_some_and(|n| belongs(n, &franchise))
                || v["original_name"]
                    .as_str()
                    .is_some_and(|n| belongs(n, &franchise))
        })
        .filter(|v| kin(v, films))
        .filter_map(|v| SearchItem::from_value(v, Some("tv")))
        .collect()
}

/// Where a title was made: TMDB's origin countries, else its production
/// countries.
fn countries(v: &Value) -> Vec<String> {
    let origin: Vec<String> = v["origin_country"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|c| c.as_str().map(str::to_string))
        .collect();
    if !origin.is_empty() {
        return origin;
    }
    v["production_countries"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|c| c["iso_3166_1"].as_str().map(str::to_string))
        .collect()
}

/// Whether a show found by name comes from where a collection's films do:
/// the language one of them was made in, and when both say, a country in
/// common. With no films to compare, nothing joins.
pub fn same_origin(show: &Value, films: &[Value]) -> bool {
    let language = show["original_language"].as_str().unwrap_or_default();
    let made_in = countries(show);
    films.iter().any(|film| {
        let same_language =
            !language.is_empty() && film["original_language"].as_str() == Some(language);
        let theirs = countries(film);
        let same_country =
            made_in.is_empty() || theirs.is_empty() || made_in.iter().any(|c| theirs.contains(c));
        same_language && same_country
    })
}

/// A show and a collection's films are one franchise when the show comes
/// from where they do and fits their years and their kind (`fits`).
pub fn kin(show: &Value, films: &[Value]) -> bool {
    let Some(item) = SearchItem::from_value(show, Some("tv")) else {
        return false;
    };
    let items: Vec<SearchItem> = films
        .iter()
        .filter_map(|f| SearchItem::from_value(f, Some("movie")))
        .collect();
    same_origin(show, films) && fits(&item, &items)
}

/// TMDB's genre for animation, the same id for films and shows.
const ANIMATION: i64 = 16;

/// Whether a show found by name really is the films' franchise. A name is
/// shared too easily: "The Avengers" is also a 1961 British spy series and two
/// cartoons. So a show may start at most ten years before the first film, and
/// is a cartoon only when one of the films is.
pub fn fits(show: &SearchItem, films: &[SearchItem]) -> bool {
    if films.is_empty() {
        return true;
    }
    let first = films.iter().filter_map(|f| f.year).min();
    if let (Some(first), Some(year)) = (first, show.year) {
        if year < first - 10 {
            return false;
        }
    }
    let cartoon = |i: &SearchItem| i.genre_ids.contains(&ANIMATION);
    !cartoon(show) || films.iter().any(cartoon)
}

/// The film collection a show is the beginning of, when TMDB has one by its
/// name.
pub async fn collection_of_show(state: &AppState, show_name: &str) -> Option<i64> {
    let raw = state
        .tmdb
        .search_named("collection", show_name)
        .await
        .ok()?;
    raw["results"]
        .as_array()?
        .iter()
        .find(|c| {
            c["name"]
                .as_str()
                .is_some_and(|name| belongs(show_name, &franchise_of(name)))
        })
        .and_then(|c| c["id"].as_i64())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_word_collection_is_not_part_of_the_name() {
        assert_eq!(
            franchise_of("Demon Slayer: Kimetsu no Yaiba Collection"),
            "demon slayer: kimetsu no yaiba"
        );
        assert_eq!(franchise_of("Pokémon Collection"), "pokemon");
    }

    #[test]
    fn a_show_belongs_by_its_name_or_its_name_and_a_subtitle() {
        let f = franchise_of("Demon Slayer: Kimetsu no Yaiba Collection");
        assert!(belongs("Demon Slayer: Kimetsu no Yaiba", &f));
        let titan = franchise_of("Attack on Titan Collection");
        assert!(belongs("Attack on Titan: Junior High", &titan));
        assert!(belongs("Attack on Titan", &titan));
        // A longer word is another name, not a subtitle.
        assert!(!belongs("Attack on Titanic", &titan));
        assert!(!belongs("Demon Slayer", &f));
        // Two letters match too much to mean anything.
        assert!(!belongs("It", &franchise_of("It Collection")));
    }

    #[test]
    fn a_show_of_the_same_name_must_fit_the_films() {
        let item = |year: i32, animated: bool| SearchItem {
            year: Some(year),
            genre_ids: if animated { vec![16] } else { vec![28] },
            ..SearchItem::default()
        };
        let avengers = vec![item(2012, false), item(2015, false), item(2026, false)];
        assert!(!fits(&item(1961, false), &avengers), "a 1961 spy series");
        assert!(!fits(&item(2010, true), &avengers), "a cartoon");
        assert!(fits(&item(2021, false), &avengers));
        // Demon Slayer: the show came first, and the films are animated too.
        let slayer = vec![item(2020, true), item(2025, true)];
        assert!(fits(&item(2019, true), &slayer));
        // Star Wars: one animated film lets the cartoons in.
        let stars = vec![item(1977, false), item(2008, true), item(2019, false)];
        assert!(fits(&item(2008, true), &stars));
    }

    #[test]
    fn a_show_of_the_same_name_from_elsewhere_is_another_work() {
        use serde_json::json;
        // TMDB's "Dark Collection": two Japanese films from 2011.
        let dark_films = [
            json!({"id": 1, "title": "Dark", "release_date": "2011-01-01",
                   "original_language": "ja", "origin_country": ["JP"]}),
            json!({"id": 2, "title": "Dark 2", "release_date": "2011-06-01",
                   "original_language": "ja", "production_countries": [{"iso_3166_1": "JP"}]}),
        ];
        let netflix_dark = json!({"id": 70523, "name": "Dark", "first_air_date": "2017-12-01",
            "original_language": "de", "origin_country": ["DE"]});
        assert!(!kin(&netflix_dark, &dark_films));
        // Dune: Prophecy is Dune's: English, American, after the films.
        let dune = [
            json!({"id": 438631, "title": "Dune", "release_date": "2021-09-15",
            "original_language": "en", "origin_country": ["US"]}),
        ];
        let prophecy = json!({"id": 90228, "name": "Dune: Prophecy", "first_air_date": "2024-11-17",
            "original_language": "en", "origin_country": ["US"]});
        assert!(kin(&prophecy, &dune));
        // One language, another country: a remake's home, not the franchise's.
        let british = json!({"id": 3, "name": "Dune", "first_air_date": "2022-01-01",
            "original_language": "en", "origin_country": ["GB"]});
        assert!(!kin(&british, &dune));
        // A country neither side names leaves the language to decide.
        let unnamed = json!({"id": 4, "name": "Dune", "first_air_date": "2022-01-01",
            "original_language": "en"});
        assert!(kin(&unnamed, &dune));
        assert!(!kin(&prophecy, &[]), "no films, nothing to belong to");
    }
}
