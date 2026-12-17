//! What a title's page says about the title itself, beyond its people and
//! pictures: its own name, where and in what language it was made, who
//! shows it, what it cost, and where else to read about it.
//!
//! All of it is read from the detail TMDB already sends for the page
//! (AniList's is put in the same shape by `anilist::media::as_tmdb`), so none
//! of it costs a call. Everything here is pure: a detail in, plain values
//! out, tested without a provider.

use serde::Serialize;
use serde_json::Value;

use super::models::{i64_at, str_at, unique_by};
use crate::catalog::Externals;

/// Who first showed a show: a channel or a streamer.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Network {
    pub id: i64,
    pub name: String,
    pub logo_path: Option<String>,
}

#[derive(Debug, Default, Clone, Serialize, PartialEq)]
pub struct Facts {
    /// The name it was made under, when that is not the name shown.
    pub original_name: Option<String>,
    /// ISO 639-1, as TMDB writes it; the page names the language.
    pub original_language: Option<String>,
    /// ISO 3166-1 codes, at most three; the page names the countries.
    pub countries: Vec<String>,
    pub networks: Vec<Network>,
    /// In whole dollars, as TMDB has them; none when TMDB has 0.
    pub budget: Option<i64>,
    pub revenue: Option<i64>,
    /// AniList's form in words: "OVA", "TV short", "One shot".
    pub format: Option<String>,
    /// What an anime was made from, in words: "Manga", "Light novel".
    pub source: Option<String>,
    /// The season an anime first aired in: "Fall 2024".
    pub season: Option<String>,
    /// Who published the English edition a book's page shows.
    pub publisher: Option<String>,
    /// That edition's ISBN-13, the number a shop or library finds it by.
    pub isbn: Option<String>,
    /// How many editions of a book are listed, when more than one.
    pub editions: Option<i64>,
    /// The series a book belongs to and where in it, as Hardcover knows.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub series: Option<Series>,
}

/// A book's series: "The Empyrean", book 1.
#[derive(Debug, Clone, Default, Serialize, PartialEq)]
pub struct Series {
    pub name: String,
    /// Its place, when it has one: 1, 2, or 1.5 for a novella between.
    pub position: Option<f64>,
    /// The series' books in reading order, this one among them.
    pub books: Vec<SeriesBook>,
}

/// One book of a series, as its card on the page needs it.
#[derive(Debug, Clone, Default, Serialize, PartialEq)]
pub struct SeriesBook {
    pub hardcover_id: i64,
    pub name: String,
    pub position: f64,
    pub year: Option<i64>,
    pub poster_path: String,
}

/// The countries TMDB names at most on a page; a co-production of nine reads
/// as a list of flags, not as where it is from.
const MOST_COUNTRIES: usize = 3;

/// The networks named at most. TMDB lists every local station that carried
/// an anime (Jujutsu Kaisen has 28), the one it was made for first.
const MOST_NETWORKS: usize = 3;

/// Whether two names are the same to a reader: case, accents and signs aside.
fn same_name(a: &str, b: &str) -> bool {
    crate::text::fold(a) == crate::text::fold(b)
}

/// AniList's capitals as words: `LIGHT_NOVEL` is "Light novel".
fn words(raw: &str) -> String {
    let lower = raw.replace('_', " ").to_lowercase();
    let mut letters = lower.chars();
    match letters.next() {
        Some(first) => first.to_uppercase().chain(letters).collect(),
        None => String::new(),
    }
}

/// AniList's format as a reader would say it. TV and MANGA say nothing the
/// page does not already, so they have no line.
fn format_name(raw: &str) -> Option<String> {
    match raw {
        "TV" | "MANGA" => None,
        "TV_SHORT" => Some("TV short".into()),
        "MOVIE" => Some("Film".into()),
        "OVA" | "ONA" => Some(raw.into()),
        "NOVEL" => Some("Light novel".into()),
        other => Some(words(other)),
    }
}

fn networks(v: &Value) -> Vec<Network> {
    let out = v
        .get("networks")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|n| {
                    Some(Network {
                        id: i64_at(n, "id")?,
                        name: str_at(n, "name").filter(|n| !n.trim().is_empty())?,
                        logo_path: str_at(n, "logo_path"),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    let mut out = unique_by(out, |n: &Network| n.id);
    out.truncate(MOST_NETWORKS);
    out
}

/// Where it is from: TMDB's `origin_country`, which a show always has and a
/// film has had since 2024, else the countries that produced a film.
fn countries(v: &Value) -> Vec<String> {
    let origin: Vec<String> = v
        .get("origin_country")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();
    let found = if origin.is_empty() {
        v.get("production_countries")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(|c| str_at(c, "iso_3166_1"))
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default()
    } else {
        origin
    };
    let mut found = unique_by(
        found
            .into_iter()
            .filter(|c| c.len() == 2 && c.chars().all(|ch| ch.is_ascii_uppercase()))
            .collect(),
        |c: &String| c.clone(),
    );
    found.truncate(MOST_COUNTRIES);
    found
}

/// A detail's facts. `name` is the name the page shows, to leave the
/// original out when it is the same.
pub fn facts(v: &Value, name: &str) -> Facts {
    let original = str_at(v, "original_title")
        .or_else(|| str_at(v, "original_name"))
        .filter(|o| !same_name(o, name));
    let money = |key: &str| i64_at(v, key).filter(|n| *n > 0);
    let season = match (str_at(v, "anime_season"), i64_at(v, "anime_season_year")) {
        (Some(season), Some(year)) => Some(format!("{} {year}", words(&season))),
        _ => None,
    };
    Facts {
        original_name: original,
        // TMDB writes "xx" for a film with no language and "zxx" for none spoken.
        original_language: str_at(v, "original_language")
            .filter(|l| l.len() == 2 && l != "xx" && l.chars().all(|c| c.is_ascii_lowercase())),
        countries: countries(v),
        networks: networks(v),
        budget: money("budget"),
        revenue: money("revenue"),
        format: str_at(v, "anime_format").and_then(|f| format_name(&f)),
        source: str_at(v, "anime_source")
            .filter(|s| s != "OTHER")
            .map(|s| words(&s)),
        season,
        publisher: str_at(v, "publisher"),
        isbn: v["isbns"]
            .as_array()
            .and_then(|list| list.first())
            .and_then(Value::as_str)
            .map(str::to_string),
        editions: i64_at(v, "editions").filter(|n| *n > 1),
        series: str_at(&v["series"], "name")
            .filter(|n| !n.trim().is_empty())
            .map(|name| Series {
                name,
                position: v["series"]["position"].as_f64().filter(|p| *p > 0.0),
                books: v["series"]["books"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|b| {
                        Some(SeriesBook {
                            hardcover_id: b["hardcover_id"].as_i64().filter(|id| *id > 0)?,
                            name: str_at(b, "name")?,
                            position: b["position"].as_f64()?,
                            year: i64_at(b, "year"),
                            // Only Frog's own picture paths; never an address.
                            poster_path: str_at(b, "poster_path")
                                .filter(|p| p.starts_with("/hardcover/"))?,
                        })
                    })
                    .collect(),
            }),
    }
}

/// Somewhere else to read about a title.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Link {
    /// Whose page it is, as the page names it: "Official site", "IMDb".
    pub site: &'static str,
    pub url: String,
}

/// The title's own site when it has one, then each provider's page for it,
/// by the ids Frog keeps. An address that is not http or https is left out:
/// TMDB's `homepage` is typed in by its contributors.
pub fn links(v: &Value, kind: &str, external: &Externals) -> Vec<Link> {
    let mut out = Vec::new();
    if let Some(home) = str_at(v, "homepage")
        .filter(|h| h.starts_with("https://") || h.starts_with("http://"))
        .filter(|h| !h.contains(char::is_whitespace))
    {
        out.push(Link {
            site: "Official site",
            url: home,
        });
    }
    if let Some(imdb) = external.imdb.first().filter(|id| id.starts_with("tt")) {
        out.push(Link {
            site: "IMDb",
            url: format!("https://www.imdb.com/title/{imdb}/"),
        });
    }
    if let Some(tmdb) = &external.tmdb {
        let section = if tmdb.kind == "movie" { "movie" } else { "tv" };
        out.push(Link {
            site: "TMDB",
            url: format!("https://www.themoviedb.org/{section}/{}", tmdb.id),
        });
    }
    if let Some(id) = external.anilist.first() {
        let section = if kind == "manga" { "manga" } else { "anime" };
        out.push(Link {
            site: "AniList",
            url: format!("https://anilist.co/{section}/{id}"),
        });
    }
    if let Some(slug) = str_at(v, "hardcover_slug")
        .filter(|s| !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '-'))
    {
        out.push(Link {
            site: "Hardcover",
            url: format!("https://hardcover.app/books/{slug}"),
        });
    }
    if let Some(work) = external.openlibrary.first() {
        out.push(Link {
            site: "Open Library",
            url: format!("https://openlibrary.org/works/OL{work}W"),
        });
    }
    // Google Books opens a book by its ISBN, and shows a preview where the
    // publisher allows one. A link needs no key and asks Google nothing.
    if let Some(isbn) = v["isbns"]
        .as_array()
        .and_then(|list| list.first())
        .and_then(Value::as_str)
        .filter(|i| i.len() == 13 && i.chars().all(|c| c.is_ascii_digit()))
    {
        out.push(Link {
            site: "Google Books",
            url: format!("https://books.google.com/books?vid=ISBN{isbn}"),
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::TmdbRef;
    use serde_json::json;

    #[test]
    fn a_book_says_who_published_it_and_where_to_find_it() {
        let v = json!({
            "publisher": "Ballantine Books",
            "isbns": ["9780593135204", "9780593135211"],
            "editions": 41
        });
        let said = facts(&v, "Project Hail Mary");
        assert_eq!(said.publisher.as_deref(), Some("Ballantine Books"));
        assert_eq!(said.isbn.as_deref(), Some("9780593135204"));
        assert_eq!(said.editions, Some(41));
        // One edition is the book itself, not a count worth a line.
        assert_eq!(facts(&json!({ "editions": 1 }), "x").editions, None);

        let external = Externals {
            openlibrary: vec![21745884],
            ..Externals::default()
        };
        let found: Vec<(&str, String)> = links(&v, "book", &external)
            .into_iter()
            .map(|l| (l.site, l.url))
            .collect();
        assert_eq!(
            found,
            [
                (
                    "Open Library",
                    "https://openlibrary.org/works/OL21745884W".to_string()
                ),
                (
                    "Google Books",
                    "https://books.google.com/books?vid=ISBN9780593135204".to_string()
                ),
            ]
        );
        // An ISBN that is not thirteen digits is never put in an address.
        let odd = json!({ "isbns": ["978059313520X&q=1"] });
        assert!(links(&odd, "book", &Externals::default()).is_empty());
    }

    #[test]
    fn a_book_from_hardcover_says_its_series_and_links_to_it() {
        let v = json!({
            "series": { "name": "The Empyrean", "position": 1.0 },
            "hardcover_slug": "fourth-wing"
        });
        let said = facts(&v, "Fourth Wing");
        assert_eq!(
            said.series,
            Some(Series {
                name: "The Empyrean".into(),
                position: Some(1.0),
                books: Vec::new(),
            })
        );
        let found = links(&v, "book", &Externals::default());
        assert_eq!(found[0].site, "Hardcover");
        assert_eq!(found[0].url, "https://hardcover.app/books/fourth-wing");
        // A slug that is not one never goes into an address.
        let odd = json!({ "hardcover_slug": "x?y=1" });
        assert!(links(&odd, "book", &Externals::default()).is_empty());
        assert_eq!(facts(&json!({ "series": null }), "x").series, None);
    }

    #[test]
    fn an_original_name_shows_only_when_it_differs() {
        let v = json!({ "original_title": "Sen to Chihiro no Kamikakushi" });
        assert_eq!(
            facts(&v, "Spirited Away").original_name.as_deref(),
            Some("Sen to Chihiro no Kamikakushi")
        );
        let v = json!({ "original_name": "BREAKING BAD" });
        assert_eq!(facts(&v, "Breaking Bad").original_name, None);
    }

    #[test]
    fn a_film_falls_back_on_who_produced_it() {
        let v = json!({ "production_countries": [
            { "iso_3166_1": "FR" }, { "iso_3166_1": "BE" }, { "iso_3166_1": "FR" },
            { "iso_3166_1": "DE" }, { "iso_3166_1": "IT" }
        ] });
        assert_eq!(facts(&v, "x").countries, ["FR", "BE", "DE"]);
        let v =
            json!({ "origin_country": ["KR"], "production_countries": [{ "iso_3166_1": "US" }] });
        assert_eq!(facts(&v, "x").countries, ["KR"]);
    }

    #[test]
    fn nothing_is_said_about_what_tmdb_does_not_know() {
        let v = json!({ "budget": 0, "revenue": 0, "original_language": "xx", "networks": [] });
        assert_eq!(facts(&v, "x"), Facts::default());
    }

    #[test]
    fn a_show_names_its_networks_once() {
        let v = json!({ "networks": [
            { "id": 49, "name": "HBO", "logo_path": "/hbo.png" },
            { "id": 49, "name": "HBO", "logo_path": "/hbo.png" },
            { "id": 0, "name": "" }
        ] });
        let found = facts(&v, "x").networks;
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].name, "HBO");

        // Every local station that carried it is not who it was made for.
        let many: Vec<Value> = (1..=28)
            .map(|id| json!({ "id": id, "name": format!("Station {id}") }))
            .collect();
        let found = facts(&json!({ "networks": many }), "x").networks;
        assert_eq!(found.len(), MOST_NETWORKS);
        assert_eq!(found[0].name, "Station 1");
    }

    #[test]
    fn anilist_words_read_as_words() {
        let v = json!({
            "anime_format": "TV_SHORT", "anime_source": "LIGHT_NOVEL",
            "anime_season": "FALL", "anime_season_year": 2024
        });
        let f = facts(&v, "x");
        assert_eq!(f.format.as_deref(), Some("TV short"));
        assert_eq!(f.source.as_deref(), Some("Light novel"));
        assert_eq!(f.season.as_deref(), Some("Fall 2024"));
        // A plain series says nothing the page does not already.
        assert_eq!(facts(&json!({ "anime_format": "TV" }), "x").format, None);
        assert_eq!(facts(&json!({ "anime_source": "OTHER" }), "x").source, None);
    }

    #[test]
    fn links_come_from_the_ids_kept() {
        let external = Externals {
            tmdb: Some(TmdbRef {
                kind: "tv".into(),
                id: 1399,
            }),
            imdb: vec!["tt0944947".into()],
            anilist: vec![21],
            ..Externals::default()
        };
        let v = json!({ "homepage": "https://www.hbo.com/game-of-thrones" });
        let found = links(&v, "tv", &external);
        let sites: Vec<&str> = found.iter().map(|l| l.site).collect();
        assert_eq!(sites, ["Official site", "IMDb", "TMDB", "AniList"]);
        assert_eq!(found[2].url, "https://www.themoviedb.org/tv/1399");
        assert_eq!(found[3].url, "https://anilist.co/anime/21");
    }

    #[test]
    fn a_homepage_that_is_no_address_is_left_out() {
        let none = Externals::default();
        for bad in ["javascript:alert(1)", "www.example.com", "https://a b.com"] {
            assert!(links(&json!({ "homepage": bad }), "movie", &none).is_empty());
        }
    }
}
