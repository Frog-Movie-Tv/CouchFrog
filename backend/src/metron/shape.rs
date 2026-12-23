//! Metron's answers as Frog's shapes, and the decisions on them: which
//! series a search lists, a series as a title, its issues, and a
//! universe's reading order. Pure, so it is tested without Metron.

use serde_json::{json, Value};

use crate::tmdb::models::SearchItem;

/// Where Metron's creators start among person ids: past Open Library's
/// (a million million) and Hardcover's (two million million).
const CREATOR_BASE: i64 = 3_000_000_000_000;

/// Series types that reprint issues another series holds: a search lists
/// the issues' own series instead, so nothing shows twice.
const REPRINTS: [&str; 5] = [
    "trade paperback",
    "hard cover",
    "hardcover",
    "omnibus",
    "digital chapter",
];

/// The most series a universe may hold and still read as one reading
/// order. Marvel's and DC's main universes hold thousands; an order of
/// them says nothing.
pub const UNIVERSE_MOST: usize = 120;

/// A picture address on Metron's picture host as a path Frog serves
/// (`images`): `/metron/` and the path after the host.
pub fn image_path(url: Option<&str>) -> Option<String> {
    let url = url?.trim();
    let after_scheme = url.split_once("://")?.1;
    let path = after_scheme.split_once('/')?.1;
    (!path.is_empty() && !path.contains("..")).then(|| format!("/metron/{path}"))
}

/// A creator on Metron as a person id in Stats.
pub fn creator_id(id: i64) -> i64 {
    -(CREATOR_BASE + id)
}

/// Whether a series is one a search lists: it has issues, and it is not a
/// collected edition of another series' issues.
pub fn listable(series: &Value) -> bool {
    let kind = series["series_type"]["name"]
        .as_str()
        .unwrap_or_default()
        .to_lowercase();
    let issues = series["issue_count"].as_i64().unwrap_or(1);
    issues > 0 && !REPRINTS.iter().any(|r| kind == *r)
}

/// A series' name without the year Metron writes after it:
/// "Ultimate Spider-Man (2000)" is "Ultimate Spider-Man".
pub fn bare_name(name: &str) -> &str {
    let mut name = name.trim();
    if let Some(open) = name.rfind(" (") {
        let inside = &name[open + 2..];
        if inside.len() == 5
            && inside.ends_with(')')
            && inside[..4].chars().all(|c| c.is_ascii_digit())
        {
            name = name[..open].trim_end();
        }
    }
    // "Persepolis GN (2003)", "Saga TPB": Metron's mark for the form, not
    // the name.
    for form in [" GN", " OGN", " TPB", " HC"] {
        if let Some(bare) = name.strip_suffix(form).filter(|b| !b.trim().is_empty()) {
            name = bare.trim_end();
        }
    }
    name
}

/// What Metron's status says, as TMDB's status words, which the release
/// rules read: finished or cancelled is "Ended", the rest is running.
fn status(series: &Value) -> &'static str {
    match series["status"]
        .as_str()
        .unwrap_or_default()
        .to_lowercase()
        .as_str()
    {
        "completed" | "cancelled" | "canceled" => "Ended",
        _ => "Returning Series",
    }
}

/// The ids of the series a search answer lists that have no cover yet,
/// best answer first, at most `most`.
pub fn without_cover(data: &Value, term: &str, most: usize) -> Vec<i64> {
    let mut found = listed(data, term);
    crate::ranking::mark(&mut found, term);
    ranked(&mut found);
    found
        .iter()
        .filter(|i| i.poster_path.is_none())
        .filter_map(|i| i.metron_id)
        .take(most)
        .collect()
}

/// One search answer (`metron::search`) as cards, one per series.
pub fn listed(data: &Value, _term: &str) -> Vec<SearchItem> {
    let firsts: Vec<&Value> = data["firsts"].as_array().into_iter().flatten().collect();
    let mut out: Vec<SearchItem> = Vec::new();
    for series in data["series"].as_array().into_iter().flatten() {
        if !listable(series) {
            continue;
        }
        let Some(id) = series["id"].as_i64() else {
            continue;
        };
        let full = series["series"].as_str().unwrap_or_default();
        let name = bare_name(full);
        if name.is_empty() {
            continue;
        }
        let cover = firsts
            .iter()
            .find(|i| i["series"]["id"].as_i64() == Some(id))
            .and_then(|i| image_path(i["image"].as_str()));
        let card = json!({
            "id": id,
            "source": "metron",
            "media_type": "comic",
            "name": name,
            "release_date": series["year_began"].as_i64().map(|y| y.to_string()),
            "poster_path": cover,
            // Issues stand for readers: Metron counts no readers.
            "popularity": series["issue_count"].as_f64(),
            "authors": series["publisher"]["name"].as_str().into_iter().collect::<Vec<_>>(),
        });
        let Some(item) = SearchItem::from_value(&card, Some("comic")) else {
            continue;
        };
        if !out.iter().any(|o| o.same_as(&item)) {
            out.push(item);
        }
    }
    out
}

/// Cards best answer first; for equals, the series with a cover and more
/// issues first, then the older.
pub fn ranked(items: &mut [SearchItem]) {
    items.sort_by(|a, b| {
        let rank = |i: &SearchItem| i.rank.unwrap_or(0.0);
        rank(b)
            .partial_cmp(&rank(a))
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| b.poster_path.is_some().cmp(&a.poster_path.is_some()))
            .then_with(|| {
                b.popularity
                    .unwrap_or(0.0)
                    .partial_cmp(&a.popularity.unwrap_or(0.0))
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
            .then_with(|| a.year.cmp(&b.year))
    });
}

/// An issue's number when it counts in the run: "1", "133". "0", "½",
/// "1.5", "-1" and "Annual 1" are specials.
pub(super) fn whole_number(issue: &Value) -> Option<i64> {
    let n = issue["number"].as_str()?.trim();
    n.parse::<i64>().ok().filter(|n| *n >= 1)
}

/// A series' issues in reading order, each as the page draws it: the
/// numbered run first, #1 to its last, so an issue's place is its number
/// and "Issue 12" read is #12; then the specials (#½, #-1, #1.5) in the
/// order Metron dates them, as a show keeps its specials apart.
pub fn issues(list: &[Value]) -> Vec<Value> {
    let mut run: Vec<&Value> = list.iter().filter(|i| whole_number(i).is_some()).collect();
    run.sort_by_key(|i| whole_number(i).unwrap_or(0));
    let specials = list.iter().filter(|i| whole_number(i).is_none());
    run.into_iter()
        .chain(specials)
        .enumerate()
        .filter_map(|(at, i)| {
            Some(json!({
                "id": i["id"].as_i64()?,
                "place": at + 1,
                "number": i["number"].as_str().unwrap_or_default(),
                "name": i["issue"].as_str(),
                "cover_date": i["cover_date"].as_str(),
                "store_date": i["store_date"].as_str(),
                "image": image_path(i["image"].as_str()),
            }))
        })
        .collect()
}

/// The issue a series opens with: its lowest number, or the first listed
/// when none is a plain number.
pub fn opening(list: &[Value]) -> Option<&Value> {
    list.iter()
        .filter(|i| whole_number(i).is_some())
        .min_by_key(|i| whole_number(i))
        .or_else(|| list.first())
}

/// Who made an issue, as Frog's people: its writers first, then whoever
/// drew it.
fn makers(issue: &Value) -> Vec<Value> {
    let mut out: Vec<(u8, Value)> = Vec::new();
    for credit in issue["credits"].as_array().into_iter().flatten() {
        let (Some(id), Some(name)) = (credit["id"].as_i64(), credit["creator"].as_str()) else {
            continue;
        };
        let roles: Vec<String> = credit["role"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|r| r["name"].as_str().map(str::to_lowercase))
            .collect();
        let order = if roles.iter().any(|r| r == "writer" || r == "story") {
            0
        } else if roles
            .iter()
            .any(|r| r == "artist" || r == "penciller" || r == "illustrator")
        {
            1
        } else {
            continue;
        };
        if out.iter().any(|(_, v)| v["id"] == json!(creator_id(id))) {
            continue;
        }
        out.push((order, json!({ "id": creator_id(id), "name": name })));
    }
    out.sort_by_key(|(order, _)| *order);
    out.into_iter().map(|(_, v)| v).take(4).collect()
}

/// A series as a title, in the shape of a TMDB detail answer, from its
/// detail, its issues and its first issue's detail when there is one.
pub fn detail(series: &Value, list: &[Value], first: Option<&Value>) -> Option<Value> {
    let id = series["id"].as_i64()?;
    let name = series["name"]
        .as_str()
        .map(str::trim)
        .filter(|n| !n.is_empty())?;
    let ordered = issues(list);
    let cover = ordered
        .iter()
        .find_map(|i| i["image"].as_str().map(str::to_string))
        .or_else(|| first.and_then(|f| image_path(f["image"].as_str())));
    let dates: Vec<&str> = list
        .iter()
        .filter_map(|i| i["cover_date"].as_str())
        .collect();
    let began = dates
        .iter()
        .min()
        .map(|d| d.to_string())
        .or_else(|| series["year_began"].as_i64().map(|y| y.to_string()));
    let ended = series["year_end"]
        .as_i64()
        .map(|y| y.to_string())
        .or_else(|| dates.iter().max().map(|d| d.to_string()));
    let genres: Vec<Value> = series["genres"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|g| g["name"].as_str())
        .enumerate()
        .map(|(i, g)| json!({ "id": i, "name": g }))
        .collect();
    let makers = first.map(makers).unwrap_or_default();
    let count = series["issue_count"]
        .as_i64()
        .filter(|n| *n > 0)
        .or_else(|| (!ordered.is_empty()).then_some(ordered.len() as i64));
    Some(json!({
        "id": id,
        "source": "metron",
        "name": name,
        "original_name": Value::Null,
        "overview": series["desc"].as_str().map(str::trim).filter(|d| !d.is_empty()),
        "poster_path": cover,
        "first_air_date": began,
        "last_air_date": ended,
        "status": status(series),
        "genres": genres,
        "number_of_episodes": count,
        "credits": { "cast": [], "crew": [] },
        "created_by": makers,
        "authors": makers.iter().filter_map(|m| m["name"].as_str()).collect::<Vec<_>>(),
        "publisher": series["publisher"]["name"].as_str(),
        "imprint": series["imprint"]["name"].as_str(),
        "series_type": series["series_type"]["name"].as_str(),
        "volume": series["volume"].as_i64(),
        "year_began": series["year_began"].as_i64(),
        "year_end": series["year_end"].as_i64(),
        "associated": series["associated"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|a| Some(json!({ "metron_id": a["id"].as_i64()?, "name": a["series"].as_str()? })))
            .collect::<Vec<_>>(),
        "metron_series": id,
    }))
}

/// The universe an issue is set in, the first Metron names.
pub fn universe_of(issue: &Value) -> Option<i64> {
    issue["universes"].as_array()?.first()?["id"].as_i64()
}

/// A universe's reading order (`metron::universe`), as a title's page
/// draws it: the universe, then each series in it, oldest first, the
/// collected editions left out. `None` for a universe too large to read in
/// order, or one holding nothing besides this series.
pub fn universe_order(found: &Value, here: i64) -> Option<Value> {
    let universe = &found["universe"];
    let mut series: Vec<&Value> = found["series"]
        .as_array()?
        .iter()
        .filter(|s| listable(s))
        .collect();
    if series.len() > UNIVERSE_MOST || series.len() < 2 {
        return None;
    }
    series.sort_by(|a, b| {
        a["year_began"]
            .as_i64()
            .unwrap_or(i64::MAX)
            .cmp(&b["year_began"].as_i64().unwrap_or(i64::MAX))
            .then_with(|| {
                a["series"]
                    .as_str()
                    .unwrap_or_default()
                    .cmp(b["series"].as_str().unwrap_or_default())
            })
    });
    let entries: Vec<Value> = series
        .iter()
        .filter_map(|s| {
            let id = s["id"].as_i64()?;
            Some(json!({
                "metron_id": id,
                "name": bare_name(s["series"].as_str()?),
                "year_began": s["year_began"].as_i64(),
                "year_end": s["year_end"].as_i64(),
                "issue_count": s["issue_count"].as_i64(),
                "series_type": s["series_type"]["name"].as_str(),
                "here": id == here,
            }))
        })
        .collect();
    let at = entries.iter().position(|e| e["here"] == json!(true));
    Some(json!({
        "universe": {
            "id": universe["id"].as_i64(),
            "name": universe["name"].as_str(),
            "designation": universe["designation"].as_str().filter(|d| !d.trim().is_empty()),
            "desc": universe["desc"].as_str().filter(|d| !d.trim().is_empty()),
            "publisher": universe["publisher"]["name"].as_str(),
        },
        "at": at,
        "series": entries,
    }))
}

#[cfg(test)]
mod tests {

    #[test]
    fn a_name_loses_its_year_and_its_form() {
        assert_eq!(bare_name("Persepolis GN (2003)"), "Persepolis");
        assert_eq!(
            bare_name("Ultimate Spider-Man (2000)"),
            "Ultimate Spider-Man"
        );
        assert_eq!(bare_name("Blankets GN"), "Blankets");
        assert_eq!(bare_name("HC"), "HC");
    }
    use super::*;

    fn series(id: i64, name: &str, kind: &str, year: i64, issues: i64) -> Value {
        json!({
            "id": id, "series": name, "year_began": year, "issue_count": issues,
            "series_type": { "name": kind }, "publisher": { "name": "Marvel" },
        })
    }

    #[test]
    fn a_search_lists_each_series_once_and_no_collected_edition() {
        let data = json!({
            "series": [
                series(1, "Ultimate Spider-Man (2000)", "Ongoing Series", 2000, 133),
                series(2, "Ultimate Spider-Man (2000)", "Trade Paperback", 2001, 22),
                series(3, "Cataclysm: Ultimate Spider-Man (2014)", "Limited Series", 2014, 3),
                series(4, "Ultimate Spider-Man Omnibus (2009)", "Omnibus", 2009, 1),
                series(5, "Ultimate Spider-Man (2024)", "Ongoing Series", 2024, 0),
            ],
            "firsts": [{ "series": { "id": 1 }, "image": "https://static.metron.cloud/media/issue/1.jpg" }],
        });
        let found = listed(&data, "ultimate spider-man");
        let names: Vec<(&str, Option<i64>)> = found
            .iter()
            .map(|i| (i.name.as_str(), i.metron_id))
            .collect();
        assert_eq!(
            names,
            [
                ("Ultimate Spider-Man", Some(1)),
                ("Cataclysm: Ultimate Spider-Man", Some(3))
            ]
        );
        assert_eq!(
            found[0].poster_path.as_deref(),
            Some("/metron/media/issue/1.jpg")
        );
        assert_eq!(found[0].kind, "comic");
        assert_eq!(found[0].year, Some(2000));
    }

    #[test]
    fn a_name_loses_only_the_year_metron_adds() {
        assert_eq!(
            bare_name("Ultimate Spider-Man (2000)"),
            "Ultimate Spider-Man"
        );
        assert_eq!(bare_name("Saga"), "Saga");
        assert_eq!(bare_name("Batman (Rebirth)"), "Batman (Rebirth)");
    }

    #[test]
    fn issues_read_from_the_first_number_to_the_last() {
        let list = vec![
            json!({ "id": 12, "number": "2", "cover_date": "2000-11-01" }),
            json!({ "id": 11, "number": "1", "cover_date": "2000-10-01" }),
            json!({ "id": 13, "number": "½", "cover_date": "2000-01-01" }),
            json!({ "id": 14, "number": "10", "cover_date": "2001-08-01" }),
        ];
        let ordered = issues(&list);
        let numbers: Vec<&str> = ordered
            .iter()
            .map(|i| i["number"].as_str().unwrap())
            .collect();
        // #10 after #2, not between #1 and #2; #½ after the run.
        assert_eq!(numbers, ["1", "2", "10", "½"]);
        assert_eq!(ordered[1]["place"], json!(2));
    }

    #[test]
    fn a_universe_reads_oldest_first_and_a_huge_one_is_no_order() {
        let found = json!({
            "universe": { "id": 9, "name": "Ultimate Universe", "designation": "Earth-1610" },
            "series": [
                series(3, "Ultimate Fantastic Four (2004)", "Ongoing Series", 2004, 60),
                series(1, "Ultimate Spider-Man (2000)", "Ongoing Series", 2000, 133),
                series(2, "Ultimate X-Men (2001)", "Ongoing Series", 2001, 100),
                series(7, "Ultimate X-Men (2001)", "Trade Paperback", 2002, 20),
            ],
        });
        let order = universe_order(&found, 2).unwrap();
        let names: Vec<&str> = order["series"]
            .as_array()
            .unwrap()
            .iter()
            .map(|s| s["name"].as_str().unwrap())
            .collect();
        assert_eq!(
            names,
            [
                "Ultimate Spider-Man",
                "Ultimate X-Men",
                "Ultimate Fantastic Four"
            ]
        );
        assert_eq!(order["at"], json!(1));
        assert_eq!(order["universe"]["designation"], json!("Earth-1610"));

        let many: Vec<Value> = (0..200)
            .map(|i| series(i, "Amazing Spider-Man (1963)", "Ongoing Series", 1963, 10))
            .collect();
        assert!(universe_order(&json!({ "universe": {}, "series": many }), 1).is_none());
    }

    #[test]
    fn a_series_is_a_title_with_its_issues_counted() {
        let s = json!({
            "id": 1, "name": "Ultimate Spider-Man", "status": "Completed", "issue_count": 133,
            "desc": "Peter Parker, again.", "genres": [{ "name": "Super-Hero" }],
            "publisher": { "name": "Marvel" }, "series_type": { "name": "Ongoing Series" },
            "year_began": 2000, "year_end": 2009, "associated": [],
        });
        let first = json!({ "credits": [
            { "id": 5, "creator": "Brian Michael Bendis", "role": [{ "name": "Writer" }] },
            { "id": 6, "creator": "Mark Bagley", "role": [{ "name": "Penciller" }] },
            { "id": 7, "creator": "Someone", "role": [{ "name": "Letterer" }] },
        ]});
        let list = vec![json!({ "id": 11, "number": "1", "cover_date": "2000-10-01",
            "image": "https://static.metron.cloud/media/issue/1.jpg" })];
        let d = detail(&s, &list, Some(&first)).unwrap();
        assert_eq!(d["number_of_episodes"], json!(133));
        assert_eq!(d["status"], json!("Ended"));
        assert_eq!(d["poster_path"], json!("/metron/media/issue/1.jpg"));
        assert_eq!(d["authors"], json!(["Brian Michael Bendis", "Mark Bagley"]));
        assert_eq!(d["first_air_date"], json!("2000-10-01"));
    }
}
