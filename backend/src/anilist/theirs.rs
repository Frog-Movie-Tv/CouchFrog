//! Whether a work another source lists is AniList's: a manga or a light
//! novel, which Frog shows once, from AniList.
//!
//! Hardcover files *Monster: Perfect Edition* as a comic and *Another
//! MONSTER: The Investigative Report* as a plain book; Metron has *Lone Wolf
//! and Cub*. Each is in AniList under a name of its own, so each stood in
//! Frog twice. A work is AniList's when one of AniList's names for it, its
//! synonyms among them, is the work's, and one of its makers made it
//! (`behind`). The maker is what keeps *Emma*, Marvel's, and *Monster*,
//! Walter Dean Myers', where they are.
//!
//! AniList is asked several names in one call and its answer is kept a week,
//! so the Comics tab costs a few calls a week and a page usually none.

use serde_json::{json, Value};

use super::client::Api;
use crate::error::AppResult;
use crate::hardcover;
use crate::state::AppState;
use crate::text;

/// Names asked in one call, which AniList's limit on a query's size allows.
const TOGETHER: usize = 6;

/// A work as another source has it.
#[derive(Debug, Clone, Default)]
pub struct Work {
    pub name: String,
    pub makers: Vec<String>,
    /// Pictures: a comic, or a manga's volume. A novel of a manga's name by
    /// its maker is no volume of it.
    pub drawn: bool,
}

/// The entry of AniList a work is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Theirs {
    pub id: i64,
    pub novel: bool,
}

/// The name AniList is asked: the work's, without what says which volume or
/// printing of it this is.
fn asked(name: &str) -> String {
    let name = crate::quality::volume_of(name).unwrap_or_else(|| text::work_named(name));
    name.trim_matches(|c: char| !c.is_alphanumeric())
        .to_string()
}

/// A name with nothing in it that sources write differently: "Another
/// monster. The investigative report" is "Another MONSTER: The Investigative
/// Report". Which half of a pair is the manga and which the novel is asked
/// apart (`Work::drawn`).
fn bare(name: &str) -> String {
    let words = text::words(name);
    let end = match words.as_slice() {
        [.., a, b] if a == "light" && b == "novel" => words.len() - 2,
        [.., a] if a == "manga" || a == "novel" => words.len() - 1,
        _ => words.len(),
    };
    words[..end.max(1).min(words.len())].concat()
}

/// Whether a credit is for making the work, and not for bringing it over.
fn made(role: &str) -> bool {
    !["Translat", "Letter", "Touch", "Edit", "Assist"]
        .iter()
        .any(|other| role.starts_with(other))
}

/// The entry of AniList's among `found` a work is, if it is one. Pure.
///
/// Sources write a maker's name differently (Kentarou and Kentaro Miura), so
/// one shared word of three letters is enough beside the whole name.
pub fn behind(found: &[Value], work: &Work) -> Option<Theirs> {
    let name = bare(&asked(&work.name));
    let whole = bare(&work.name);
    let makers: Vec<String> = work.makers.iter().flat_map(|m| text::words(m)).collect();
    if name.is_empty() || makers.is_empty() {
        return None;
    }
    let volume = whole != name;
    found
        .iter()
        .filter(|media| {
            ["english", "romaji", "native"]
                .iter()
                .filter_map(|k| media["title"][*k].as_str())
                .chain(
                    media["synonyms"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(Value::as_str),
                )
                .map(bare)
                .any(|n| n == name || n == whole)
        })
        .filter(|media| {
            media["staff"]["edges"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|e| made(e["role"].as_str().unwrap_or("")))
                .filter_map(|e| e["node"]["name"]["full"].as_str())
                .flat_map(text::words)
                .any(|w| w.chars().count() >= 3 && makers.contains(&w))
        })
        .filter_map(|media| {
            Some(Theirs {
                id: media["id"].as_i64()?,
                novel: media["format"].as_str() == Some(crate::quality::NOVEL),
            })
        })
        // Pictures are the manga's; words are the novel's, and the manga's
        // only when the name says which volume it is.
        .filter(|t| {
            if work.drawn {
                !t.novel
            } else {
                t.novel || volume
            }
        })
        // AniList's own order among equals, the light novel first for words.
        .min_by_key(|t| t.novel == work.drawn)
}

fn key(name: &str) -> String {
    // 2: with what a card of it shows.
    format!("anilists:2:{}", name.to_lowercase())
}

/// What AniList has under each name, asked together for the names not kept.
/// With `kept_only` AniList is never asked, and `None` stands for a name it
/// has not been asked yet; so it does when AniList could not say.
/// `hurried` when someone waits for it.
pub async fn named(
    state: &AppState,
    names: &[String],
    kept_only: bool,
    hurried: bool,
) -> AppResult<Vec<Option<Vec<Value>>>> {
    let asked: Vec<String> = names.iter().map(|n| asked(n)).collect();
    let mut out: Vec<Option<Vec<Value>>> = Vec::with_capacity(asked.len());
    let mut missing: Vec<String> = Vec::new();
    for name in &asked {
        let kept = hardcover::kept(state, &key(name)).await?;
        if kept.is_none() && !name.is_empty() && !missing.contains(name) {
            missing.push(name.clone());
        }
        out.push(kept.and_then(|v| v.as_array().cloned()));
    }
    if kept_only || missing.is_empty() || state.config.anilist.is_none() {
        return Ok(out);
    }
    let api = Api::new(state)?;
    for some in missing.chunks(TOGETHER) {
        let vars: Vec<String> = (0..some.len()).map(|n| format!("$s{n}: String")).collect();
        let pages: Vec<String> = (0..some.len())
            .map(|n| {
                format!(
                    "s{n}: Page(perPage: 8) {{ media(search: $s{n}, type: MANGA, isAdult: false) {{
                        id type format countryOfOrigin title {{ english romaji native }} synonyms
                        coverImage {{ extraLarge }} bannerImage startDate {{ year month day }}
                        averageScore popularity
                        staff(perPage: 6, sort: RELEVANCE) {{
                          edges {{ role node {{ name {{ full }} }} }} }} }} }}"
                )
            })
            .collect();
        let query = format!("query ({}) {{ {} }}", vars.join(", "), pages.join("\n"));
        let values: serde_json::Map<String, Value> = some
            .iter()
            .enumerate()
            .map(|(n, name)| (format!("s{n}"), json!(name)))
            .collect();
        let data = if hurried {
            api.graphql_now("", &query, Value::Object(values)).await?
        } else {
            api.graphql("", &query, Value::Object(values)).await?
        };
        for (n, name) in some.iter().enumerate() {
            let media = &data[format!("s{n}")]["media"];
            let Some(found) = media.as_array() else {
                continue;
            };
            hardcover::keep(state, &key(name), media).await?;
            for (at, asked) in asked.iter().enumerate() {
                if asked == name {
                    out[at] = Some(found.clone());
                }
            }
        }
    }
    Ok(out)
}

/// What each work is of AniList's: `None` while AniList has not said,
/// `Some(None)` for one it does not have.
pub async fn find(
    state: &AppState,
    works: &[Work],
    kept_only: bool,
    hurried: bool,
) -> AppResult<Vec<Option<Option<Theirs>>>> {
    let found = with_media(state, works, kept_only, hurried).await?;
    Ok(found
        .into_iter()
        .map(|said| said.map(|theirs| theirs.map(|(theirs, _)| theirs)))
        .collect())
}

/// `find`, each with AniList's entry as it answered it.
pub async fn with_media(
    state: &AppState,
    works: &[Work],
    kept_only: bool,
    hurried: bool,
) -> AppResult<Vec<Option<Option<(Theirs, Value)>>>> {
    let names: Vec<String> = works.iter().map(|w| w.name.clone()).collect();
    let found = named(state, &names, kept_only, hurried).await?;
    Ok(found
        .into_iter()
        .zip(works)
        .map(|(found, work)| {
            found.map(|found| {
                let theirs = behind(&found, work)?;
                let media = found.into_iter().find(|m| m["id"] == theirs.id)?;
                Some((theirs, media))
            })
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn media(id: i64, format: &str, names: &[&str], by: &[(&str, &str)]) -> Value {
        json!({
            "id": id, "format": format,
            "title": { "romaji": names[0], "english": Value::Null, "native": Value::Null },
            "synonyms": &names[1..],
            "staff": { "edges": by.iter().map(|(role, name)| json!({
                "role": role, "node": { "name": { "full": name } }
            })).collect::<Vec<_>>() },
        })
    }

    fn work(name: &str, makers: &[&str], drawn: bool) -> Work {
        Work {
            name: name.into(),
            makers: makers.iter().map(|m| m.to_string()).collect(),
            drawn,
        }
    }

    #[test]
    fn a_manga_s_printing_and_its_novels_are_anilist_s() {
        let found = [
            media(
                30001,
                "MANGA",
                &["MONSTER", "몬스터"],
                &[
                    ("Story & Art", "Naoki Urasawa"),
                    ("Translator (English)", "Walter Dean"),
                ],
            ),
            media(
                40968,
                "NOVEL",
                &[
                    "Mou Hitotsu no MONSTER",
                    "Another monster. The investigative report",
                ],
                &[
                    ("Story & Art", "Naoki Urasawa"),
                    ("Story", "Takashi Nagasaki"),
                ],
            ),
        ];
        let is = |w: &Work| behind(&found, w).map(|t| t.id);
        let urasawa = &["Naoki Urasawa"][..];
        assert_eq!(
            is(&work("Monster: Perfect Edition", urasawa, true)),
            Some(30001)
        );
        assert_eq!(
            is(&work(
                "Another MONSTER：The Investigative Report",
                urasawa,
                false
            )),
            Some(40968)
        );
        // Another's book of the name, whoever translated the manga.
        assert_eq!(is(&work("Monster", &["Walter Dean Myers"], false)), None);
        assert_eq!(is(&work("Monster", &["Walter Dean Myers"], true)), None);
        assert_eq!(is(&work("Monster", &[], true)), None, "nobody named");
        // A novel of the manga's name is no volume of it, a volume is.
        assert_eq!(is(&work("Monster", urasawa, false)), None);
        assert_eq!(is(&work("Monster, Vol. 3", urasawa, false)), Some(30001));
    }

    #[test]
    fn a_manga_and_the_light_novel_of_its_name_are_told_apart() {
        let by = &[("Story", "Kugane Maruyama")][..];
        let found = [
            media(1, "MANGA", &["Overlord"], by),
            media(2, "NOVEL", &["Overlord"], by),
        ];
        let is = |name: &str, drawn: bool| {
            behind(&found, &work(name, &["Kugane Maruyama"], drawn)).map(|t| t.id)
        };
        assert_eq!(is("Overlord, Vol. 1: The Undead King", false), Some(2));
        assert_eq!(is("Overlord (Light Novel)", false), Some(2));
        assert_eq!(is("Overlord, Vol. 1 (manga)", true), Some(1));
    }
}
