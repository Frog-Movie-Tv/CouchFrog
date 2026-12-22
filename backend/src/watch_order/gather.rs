//! Asking the providers about one title's franchise, for `decide`.
//!
//! Only the worker calls this (`build`), never a page: a first look reads
//! Wikidata's query service, which is slow and asks to be spared, and up to a
//! few dozen TMDB details, each kept in TMDB's cache as a title page's is.
//! Wikidata is asked a batch of titles at a time, a second apart, with the
//! descriptive User-Agent `wikidata::select` sends.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};

use chrono::{Duration, Utc};
use serde_json::{json, Value};

use super::facts::{
    AniListFacts, Collection, Gathered, Link, Place, Screen, Seed, Universe, WdItem,
};
use super::relations::{self, Node, Walk};
use crate::catalog;
use crate::clock::Stamp;
use crate::error::AppResult;
use crate::state::AppState;
use crate::tmdb::models::SearchItem;

/// The most films and shows one franchise reads from TMDB.
const MOST_SCREENS: usize = 200;
/// A Wikidata universe bigger than this is a whole publisher's ("Marvel
/// Universe" holds every Marvel adaptation): no use as an order.
const UNIVERSE_MOST: usize = 200;
/// A media franchise bigger than this is a universe's: its members are not
/// read one by one as spin-off candidates.
const FRANCHISE_MOST: usize = 40;
/// Titles named in one Wikidata query.
const BATCH: usize = 40;
/// TMDB pages read for a keyword's titles, of each kind.
const KEYWORD_PAGES: u32 = 5;
/// How long AniList's relations are kept: they change with a new season.
const RELATIONS_DAYS: i64 = 7;

/// Everything `decide` needs about a title.
pub async fn gather(state: &AppState, title_id: i64) -> AppResult<Gathered> {
    let row = catalog::get_title(&state.pool, title_id).await?;
    let externals = catalog::externals(&state.pool, title_id).await?;
    let tmdb = externals.tmdb.clone();
    // Set by any provider read that fails along the way.
    let shaky = AtomicBool::new(false);
    let mut g = Gathered {
        seed: Seed {
            kind: row.kind.clone(),
            name: row.name.clone(),
            tmdb: tmdb.as_ref().map(|t| format!("{}/{}", t.kind, t.id)),
            anime: false,
        },
        ..Gathered::default()
    };
    if matches!(row.kind.as_str(), "manga" | "book" | "comic") {
        return Ok(g);
    }

    let anilist = crate::anilist::anilist_for_title(&state.pool, &externals).await?;
    let detail = match &tmdb {
        Some(t) => Some(detail_of(state, &t.kind, t.id).await?),
        None => None,
    };
    let animated_in_japan = detail.as_ref().is_some_and(|d| {
        let genres: Vec<i64> = d["genres"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|x| x["id"].as_i64())
            .collect();
        let mut countries: Vec<&str> = d["origin_country"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .collect();
        countries.extend(
            d["production_countries"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|c| c["iso_3166_1"].as_str()),
        );
        crate::airtime::is_anime(&genres, &countries)
    });
    g.seed.anime = anilist.is_some() || animated_in_japan || externals.primary == Some("anilist");
    if g.seed.anime {
        if let Some(start) = anilist {
            g.anilist = Some(anime(state, &shaky, title_id, start).await?);
        }
        g.shaky = shaky.load(Ordering::Relaxed);
        return Ok(g);
    }
    let (Some(t), Some(detail)) = (tmdb, detail) else {
        return Ok(g);
    };
    if let Some(mut s) = Screen::from_tmdb(&t.kind, &detail) {
        with_recurring(state, &mut s, &detail).await;
        g.screens.insert(s.key(), s);
    }
    let seed = format!("{}/{}", t.kind, t.id);

    // TMDB's collection: a film's own, or the one a show began.
    let collection_id = match t.kind.as_str() {
        "movie" => detail["belongs_to_collection"]["id"].as_i64(),
        _ => crate::franchise::collection_of_show(state, &row.name).await,
    };
    if let Some(cid) = collection_id {
        g.collection = collection(state, cid).await;
    }
    if let Some(c) = g.collection.take() {
        let films = films_of(state, &c).await;
        // A show found its collection by name alone; it is that franchise
        // only when it comes from where the films do.
        if t.kind == "movie" || crate::franchise::kin(&detail, &films) {
            g.named_shows = named_shows(state, &c, &films).await;
            g.collection = Some(c);
        } else {
            tracing::debug!(show = %row.name, collection = %c.name, "a namesake collection, not this show's");
        }
    }

    // Wikidata, from the title and its collection out along its links.
    let mut keys: Vec<String> = vec![seed.clone()];
    if let Some(c) = &g.collection {
        keys.extend(c.parts.iter().cloned());
    }
    keys.extend(g.named_shows.iter().cloned());
    g.wikidata = wikidata(state, &shaky, title_id, keys).await;

    g.universes = universes(state, &shaky, &g, &detail).await;

    // TMDB's facts on everything named.
    let mut wanted: BTreeSet<String> = BTreeSet::new();
    if let Some(c) = &g.collection {
        wanted.extend(c.parts.iter().cloned());
    }
    wanted.extend(g.named_shows.iter().cloned());
    for w in &g.wikidata {
        wanted.extend(w.tmdb.iter().cloned());
        for l in w
            .follows
            .iter()
            .chain(&w.followed_by)
            .chain(&w.based_on)
            .chain(&w.derivatives)
        {
            wanted.extend(l.tmdb.iter().cloned());
        }
    }
    for u in &g.universes {
        wanted.extend(u.members.iter().cloned());
    }
    let mut read = 0;
    for key in wanted {
        if g.screens.contains_key(&key) {
            continue;
        }
        if read >= MOST_SCREENS {
            tracing::info!(title_id, "watch order: TMDB details capped");
            break;
        }
        read += 1;
        let Some((kind, id)) = split(&key) else {
            continue;
        };
        match detail_of(state, kind, id).await {
            Ok(d) => {
                if let Some(mut s) = Screen::from_tmdb(kind, &d) {
                    with_recurring(state, &mut s, &d).await;
                    g.screens.insert(key, s);
                }
            }
            Err(e) => tracing::debug!(%key, error = %e, "watch order: no TMDB detail"),
        }
    }
    g.shaky = shaky.load(Ordering::Relaxed);
    Ok(g)
}

fn split(key: &str) -> Option<(&str, i64)> {
    let (kind, id) = key.split_once('/')?;
    Some((kind, id.parse().ok()?))
}

/// A show's characters from its whole run as well as its billing, so a
/// story thread finds who comes back in later episodes.
async fn with_recurring(state: &AppState, screen: &mut Screen, detail: &Value) {
    if screen.kind != "tv" {
        return;
    }
    let Ok(aggregate) = state
        .tmdb
        .get(
            &format!("/tv/{}/aggregate_credits", screen.tmdb_id),
            &[],
            Duration::hours(24 * 7),
        )
        .await
    else {
        return;
    };
    let episodes = detail["number_of_episodes"].as_i64().unwrap_or(0);
    for c in super::facts::recurring(&aggregate, episodes) {
        if !screen.characters.contains(&c) {
            screen.characters.push(c);
        }
    }
}

async fn detail_of(state: &AppState, kind: &str, id: i64) -> AppResult<Value> {
    if kind == "movie" {
        state.tmdb.movie(id).await
    } else {
        state.tmdb.tv(id).await
    }
}

async fn collection(state: &AppState, id: i64) -> Option<Collection> {
    let raw = state
        .tmdb
        .get(&format!("/collection/{id}"), &[], Duration::hours(24 * 7))
        .await
        .ok()?;
    let parts = raw["parts"]
        .as_array()?
        .iter()
        .filter_map(|p| p["id"].as_i64())
        .map(|id| format!("movie/{id}"))
        .collect();
    Some(Collection {
        id,
        name: raw["name"].as_str().unwrap_or_default().to_string(),
        parts,
    })
}

/// A collection's films as TMDB details them (kept a week by the cache).
async fn films_of(state: &AppState, c: &Collection) -> Vec<Value> {
    let mut films = Vec::new();
    for key in &c.parts {
        if let Some((_, id)) = split(key) {
            if let Ok(d) = state.tmdb.movie(id).await {
                films.push(d);
            }
        }
    }
    films
}

/// The shows TMDB has by the collection's name that fit its films and are
/// worth listing: Dune: Prophecy for Dune.
async fn named_shows(state: &AppState, c: &Collection, films: &[Value]) -> Vec<String> {
    let mut shows = crate::franchise::shows_of(state, &c.name, films).await;
    if crate::quality::screen(&state.pool, &mut shows, "")
        .await
        .is_err()
    {
        return Vec::new();
    }
    shows
        .iter()
        .filter_map(|s| s.tmdb_id.map(|id| format!("tv/{id}")))
        .collect()
}

/// Wikidata's items for `keys`, then for every film and show they follow,
/// are followed by or belong with, until nothing new turns up or the walk is
/// at its limit. What a title is based on, or was made into, is read but
/// not walked from: that is a different franchise more often than not.
async fn wikidata(
    state: &AppState,
    shaky: &AtomicBool,
    title_id: i64,
    keys: Vec<String>,
) -> Vec<WdItem> {
    let mut items: HashMap<String, WdItem> = HashMap::new();
    let mut asked: HashSet<String> = HashSet::new();
    let mut frontier: Vec<String> = keys;
    let mut leaves: Vec<String> = Vec::new();
    let mut series_read = false;
    for step in 0..relations::MOST_STEPS {
        frontier.retain(|k| !asked.contains(k));
        frontier.sort();
        frontier.dedup();
        if frontier.is_empty() {
            if series_read {
                break;
            }
            // Once the chain is walked: every member of its series, and of
            // its media franchise when that is small enough to be one
            // franchise's (a spin-off may name its original when the
            // original names nothing back: El Camino and Breaking Bad).
            // Franchise members are read, never walked from.
            series_read = true;
            let series: BTreeSet<String> = items.values().flat_map(|w| w.series.clone()).collect();
            frontier = members(state, shaky, "P179", &series).await;
            let franchises: BTreeSet<String> =
                items.values().flat_map(|w| w.franchises.clone()).collect();
            let family = members(state, shaky, "P8345", &franchises).await;
            if family.len() <= FRANCHISE_MOST {
                leaves.extend(family.iter().cloned());
                frontier.extend(family);
            }
            frontier.retain(|k| !asked.contains(k));
            if frontier.is_empty() {
                break;
            }
        }
        if asked.len() + frontier.len() > relations::MOST_NODES {
            tracing::info!(title_id, step, "watch order: Wikidata walk capped");
            frontier.truncate(relations::MOST_NODES.saturating_sub(asked.len()));
            if frontier.is_empty() {
                break;
            }
        }
        let batch: Vec<String> = std::mem::take(&mut frontier);
        let found = match items_of(state, &batch).await {
            Ok(found) => found,
            Err(e) => {
                tracing::info!(title_id, error = %e, "watch order: Wikidata not read");
                shaky.store(true, Ordering::Relaxed);
                break;
            }
        };
        asked.extend(batch.iter().cloned());
        let walked_from: HashSet<&String> = batch.iter().filter(|k| !leaves.contains(k)).collect();
        for item in found {
            let Some(key) = item.tmdb.clone() else {
                continue;
            };
            if walked_from.contains(&key) {
                for l in item.follows.iter().chain(&item.followed_by) {
                    frontier.extend(l.tmdb.iter().cloned());
                }
                for l in item.based_on.iter().chain(&item.derivatives) {
                    if let Some(k) = &l.tmdb {
                        frontier.push(k.clone());
                        leaves.push(k.clone());
                    }
                }
            }
            items.entry(item.qid.clone()).or_insert(item);
        }
    }
    let mut out: Vec<WdItem> = items.into_values().collect();
    out.sort_by(|a, b| a.qid.cmp(&b.qid));
    out
}

/// A Wikidata query, asked again twice when the service stumbles: it
/// answers 502 or drops the connection now and then, and a franchise's
/// walk should not end on that.
async fn ask(state: &AppState, query: &str) -> AppResult<Vec<Value>> {
    let mut last = None;
    for wait in [0, 3, 8] {
        if wait > 0 {
            tokio::time::sleep(std::time::Duration::from_secs(wait)).await;
        }
        match crate::wikidata::select(state, query).await {
            Ok(rows) => return Ok(rows),
            Err(e) => last = Some(e),
        }
    }
    Err(last.expect("asked at least once"))
}

fn qid(url: &str) -> String {
    url.rsplit('/').next().unwrap_or(url).to_string()
}

/// `"1" "2"` for a SPARQL VALUES list of TMDB ids of one kind.
fn ids_of(keys: &[String], kind: &str) -> String {
    keys.iter()
        .filter_map(|k| split(k))
        .filter(|(k, _)| *k == kind)
        .map(|(_, id)| format!("\"{id}\""))
        .collect::<Vec<_>>()
        .join(" ")
}

/// The facts of some films and shows, `BATCH` to a query.
async fn items_of(state: &AppState, keys: &[String]) -> AppResult<Vec<WdItem>> {
    let mut out: Vec<WdItem> = Vec::new();
    for chunk in keys.chunks(BATCH) {
        let query = items_query(chunk);
        let rows = ask(state, &query).await?;
        out.extend(read_items(&rows));
    }
    Ok(out)
}

/// The query for some films' and shows' facts. A kind with no ids gets no
/// branch at all: an empty VALUES list makes the query service read every
/// title on Wikidata, a minute and then an error.
pub fn items_query(keys: &[String]) -> String {
    let mut branches: Vec<String> = Vec::new();
    for (kind, var, property) in [("movie", "tm", "P4947"), ("tv", "tt", "P4983")] {
        let ids = ids_of(keys, kind);
        if !ids.is_empty() {
            branches.push(format!(
                "{{ VALUES ?{var} {{ {ids} }} ?item wdt:{property} ?{var} . }}"
            ));
        }
    }
    format!(
        "SELECT ?item ?tm ?tt ?p ?o ?otm ?ott ?oLabel WHERE {{
  {}
  VALUES ?p {{ wdt:P31 wdt:P136 wdt:P155 wdt:P156 wdt:P144 wdt:P4969 wdt:P179 wdt:P8345 wdt:P1434 }}
  ?item ?p ?o .
  OPTIONAL {{ ?o wdt:P4947 ?otm . }}
  OPTIONAL {{ ?o wdt:P4983 ?ott . }}
  SERVICE wikibase:label {{ bd:serviceParam wikibase:language \"en\". }}
}}",
        branches.join("\n  UNION ")
    )
}

/// Wikidata's rows as items, one per film or show.
pub fn read_items(rows: &[Value]) -> Vec<WdItem> {
    use crate::wikidata::value;
    let mut items: HashMap<String, WdItem> = HashMap::new();
    for row in rows {
        let (Some(item), Some(p), Some(o)) = (value(row, "item"), value(row, "p"), value(row, "o"))
        else {
            continue;
        };
        let key = value(row, "tm")
            .map(|id| format!("movie/{id}"))
            .or_else(|| value(row, "tt").map(|id| format!("tv/{id}")));
        let entry = items.entry(qid(item)).or_insert_with(|| WdItem {
            qid: qid(item),
            tmdb: key.clone(),
            ..WdItem::default()
        });
        if entry.tmdb.is_none() {
            entry.tmdb = key;
        }
        let target = qid(o);
        let link = Link {
            qid: target.clone(),
            tmdb: value(row, "otm")
                .map(|id| format!("movie/{id}"))
                .or_else(|| value(row, "ott").map(|id| format!("tv/{id}"))),
        };
        let add = |list: &mut Vec<Link>| match list.iter_mut().find(|l| l.qid == link.qid) {
            Some(l) => {
                if l.tmdb.is_none() {
                    l.tmdb = link.tmdb.clone();
                }
            }
            None => list.push(link.clone()),
        };
        let push = |list: &mut Vec<String>, v: String| {
            if !list.contains(&v) {
                list.push(v);
            }
        };
        match p.rsplit('/').next().unwrap_or(p) {
            "P31" | "P136" => {
                if let Some(label) = value(row, "oLabel") {
                    push(&mut entry.types, crate::text::fold(label));
                }
            }
            "P155" => add(&mut entry.follows),
            "P156" => add(&mut entry.followed_by),
            "P144" => add(&mut entry.based_on),
            "P4969" => add(&mut entry.derivatives),
            "P179" => push(&mut entry.series, target),
            "P8345" => push(&mut entry.franchises, target),
            "P1434" => push(&mut entry.universes, target),
            _ => {}
        }
    }
    let mut out: Vec<WdItem> = items.into_values().collect();
    out.sort_by(|a, b| a.qid.cmp(&b.qid));
    out
}

/// The films and shows with `property` set to any of `of`, as TMDB keys.
async fn members(
    state: &AppState,
    shaky: &AtomicBool,
    property: &str,
    of: &BTreeSet<String>,
) -> Vec<String> {
    if of.is_empty() {
        return Vec::new();
    }
    let values = of
        .iter()
        .map(|q| format!("wd:{q}"))
        .collect::<Vec<_>>()
        .join(" ");
    let query = format!(
        "SELECT ?tm ?tt WHERE {{
  VALUES ?s {{ {values} }}
  ?item wdt:{property} ?s .
  OPTIONAL {{ ?item wdt:P4947 ?tm . }}
  OPTIONAL {{ ?item wdt:P4983 ?tt . }}
  FILTER(BOUND(?tm) || BOUND(?tt))
}} LIMIT {}",
        UNIVERSE_MOST + 1
    );
    match ask(state, &query).await {
        Ok(rows) => keys_of(&rows),
        Err(e) => {
            tracing::info!(error = %e, "watch order: Wikidata members not read");
            shaky.store(true, Ordering::Relaxed);
            Vec::new()
        }
    }
}

fn keys_of(rows: &[Value]) -> Vec<String> {
    use crate::wikidata::value;
    let mut out: Vec<String> = Vec::new();
    for row in rows {
        let key = value(row, "tm")
            .map(|id| format!("movie/{id}"))
            .or_else(|| value(row, "tt").map(|id| format!("tv/{id}")));
        if let Some(k) = key {
            if !out.contains(&k) {
                out.push(k);
            }
        }
    }
    out
}

/// The universes a title is in: a TMDB keyword many titles share that names
/// a universe, and Wikidata's fictional universe (P1434). The two are one
/// universe when both are there. A small one (Game of Thrones and House of
/// the Dragon in Westeros) is kept too: `decide` makes it a franchise.
async fn universes(
    state: &AppState,
    shaky: &AtomicBool,
    g: &Gathered,
    detail: &Value,
) -> Vec<Universe> {
    let mut found: Vec<Universe> = Vec::new();
    let seed = g.seed.tmdb.clone().unwrap_or_default();
    let seed_wd = g.wikidata.iter().find(|w| w.tmdb.as_ref() == Some(&seed));
    for u in seed_wd.map(|w| w.universes.clone()).unwrap_or_default() {
        let members = members(state, shaky, "P1434|wdt:P179", &BTreeSet::from([u.clone()])).await;
        if members.len() < 2 || members.len() > UNIVERSE_MOST {
            continue;
        }
        let name = label(state, &u)
            .await
            .unwrap_or_else(|| g.seed.name.clone());
        found.push(Universe {
            key: format!("wikidata:{u}"),
            name,
            members,
        });
    }
    // The biggest first: a keyword extends that one.
    found.sort_by_key(|u| std::cmp::Reverse(u.members.len()));
    let keywords = detail["keywords"]["keywords"]
        .as_array()
        .or_else(|| detail["keywords"]["results"].as_array())
        .cloned()
        .unwrap_or_default();
    for k in keywords {
        let (Some(id), Some(name)) = (k["id"].as_i64(), k["name"].as_str()) else {
            continue;
        };
        if !names_a_universe(name) {
            continue;
        }
        // A keyword only proposes: TMDB's contributors file X-Men '97 and
        // the Netflix Marvel shows under the MCU's keyword. A title it adds
        // must also be placed in the universe by Wikidata, and a keyword with
        // no Wikidata universe to check against makes none.
        let Some(u) = found.first_mut() else {
            tracing::debug!(
                keyword = name,
                "watch order: a universe keyword with no Wikidata universe"
            );
            continue;
        };
        let candidates: Vec<String> = by_keyword(state, id)
            .await
            .into_iter()
            .filter(|m| !u.members.contains(m))
            .collect();
        let Some(qid) = u.key.strip_prefix("wikidata:") else {
            continue;
        };
        for m in confirmed(state, shaky, qid, &candidates).await {
            if !u.members.contains(&m) {
                u.members.push(m);
            }
        }
    }
    found
}

/// Of titles a keyword proposes for a universe, those Wikidata places in it:
/// set in it, part of it, or part of one of its parts (the MCU's phases).
async fn confirmed(
    state: &AppState,
    shaky: &AtomicBool,
    universe: &str,
    candidates: &[String],
) -> Vec<String> {
    let mut branches: Vec<String> = Vec::new();
    for (kind, var, property) in [("movie", "tm", "P4947"), ("tv", "tt", "P4983")] {
        let ids = ids_of(candidates, kind);
        // An empty VALUES makes the service read every title it has.
        if !ids.is_empty() {
            branches.push(format!(
                "{{ VALUES ?{var} {{ {ids} }} ?item wdt:{property} ?{var} . }}"
            ));
        }
    }
    if branches.is_empty() {
        return Vec::new();
    }
    let query = format!(
        "SELECT DISTINCT ?tm ?tt WHERE {{
  {}
  ?item (wdt:P1434|wdt:P179|wdt:P361|((wdt:P179|wdt:P361)/(wdt:P179|wdt:P361))) wd:{universe} .
}}",
        branches.join("\n  UNION ")
    );
    match ask(state, &query).await {
        Ok(rows) => keys_of(&rows),
        Err(e) => {
            tracing::info!(error = %e, "watch order: Wikidata did not confirm a universe's titles");
            shaky.store(true, Ordering::Relaxed);
            Vec::new()
        }
    }
}

/// Whether a TMDB keyword names a shared universe rather than a subject:
/// "marvel cinematic universe (mcu)", "dc extended universe (dceu)",
/// "monsterverse". Its size is checked apart.
pub fn names_a_universe(keyword: &str) -> bool {
    let k = crate::text::fold(keyword);
    k.contains("cinematic universe")
        || k.contains("extended universe")
        || k.split_whitespace()
            .next_back()
            .is_some_and(|w| w.ends_with("verse") && w != "universe" && w.len() > 6)
}

/// "marvel cinematic universe (mcu)" as a name: "Marvel Cinematic Universe".
pub fn keyword_name(keyword: &str) -> String {
    keyword
        .split('(')
        .next()
        .unwrap_or(keyword)
        .split_whitespace()
        .map(|w| {
            let mut c = w.chars();
            c.next()
                .map(|f| f.to_uppercase().collect::<String>() + c.as_str())
                .unwrap_or_default()
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Every film and show TMDB files under a keyword that is worth listing.
async fn by_keyword(state: &AppState, keyword: i64) -> Vec<String> {
    let mut items: Vec<SearchItem> = Vec::new();
    for kind in ["movie", "tv"] {
        for page in 1..=KEYWORD_PAGES {
            let Ok(raw) = state
                .tmdb
                .discover(
                    kind,
                    &[
                        ("with_keywords", keyword.to_string()),
                        ("sort_by", "primary_release_date.asc".into()),
                    ],
                    page,
                )
                .await
            else {
                break;
            };
            items.extend(
                raw["results"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|v| SearchItem::from_value(v, Some(kind))),
            );
            if raw["total_pages"].as_u64().unwrap_or(1) <= u64::from(page) {
                break;
            }
        }
    }
    // Documentaries and making-ofs share the keyword; the gate leaves them out.
    if crate::quality::screen(&state.pool, &mut items, "")
        .await
        .is_err()
    {
        return Vec::new();
    }
    items
        .iter()
        .filter_map(|i| i.tmdb_id.map(|id| format!("{}/{id}", i.kind)))
        .collect()
}

async fn label(state: &AppState, q: &str) -> Option<String> {
    let query =
        format!("SELECT ?l WHERE {{ wd:{q} rdfs:label ?l . FILTER(LANG(?l) = \"en\") }} LIMIT 1");
    let rows = ask(state, &query).await.ok()?;
    rows.first()
        .and_then(|r| crate::wikidata::value(r, "l"))
        .map(str::to_string)
}

// --- AniList ---------------------------------------------------------------

/// An anime's relations walked to their end, and where the anime lists put
/// each anime on TMDB.
async fn anime(
    state: &AppState,
    shaky: &AtomicBool,
    title_id: i64,
    start: i64,
) -> AppResult<AniListFacts> {
    let mut nodes: HashMap<i64, Node> = HashMap::new();
    let mut failed: HashSet<i64> = HashSet::new();
    loop {
        match relations::walk(start, &nodes, false) {
            Walk::Done(_) => break,
            Walk::Need(ids) => {
                let ids: Vec<i64> = ids.into_iter().filter(|i| !failed.contains(i)).collect();
                if ids.is_empty() || nodes.len() >= relations::MOST_NODES {
                    tracing::info!(
                        title_id,
                        read = nodes.len(),
                        "watch order: AniList walk capped"
                    );
                    break;
                }
                for id in ids {
                    match relations_of(state, id).await {
                        Ok(Some(node)) => {
                            nodes.insert(id, node);
                        }
                        Ok(None) => {
                            failed.insert(id);
                        }
                        Err(e) => {
                            tracing::info!(title_id, id, error = %e, "watch order: AniList not read");
                            shaky.store(true, Ordering::Relaxed);
                            failed.insert(id);
                        }
                    }
                }
            }
        }
    }
    let mut ids: BTreeSet<i64> = nodes.keys().copied().collect();
    for n in nodes.values() {
        ids.extend(n.edges.iter().map(|(_, w)| w.id));
    }
    let mut places = HashMap::new();
    for id in ids {
        let row: Option<(String, i64, Option<i64>, Option<i64>)> = sqlx::query_as(
            "SELECT tmdb_kind, tmdb_id, tmdb_season, tmdb_offset FROM anime_map
              WHERE anilist_id = ? AND tmdb_kind IN ('movie', 'tv') AND tmdb_id IS NOT NULL",
        )
        .bind(id)
        .fetch_optional(&state.pool)
        .await?;
        if let Some((kind, tmdb_id, season, offset)) = row {
            places.insert(
                id,
                Place {
                    kind,
                    tmdb_id,
                    season,
                    offset,
                },
            );
        }
    }
    Ok(AniListFacts {
        start,
        nodes,
        places,
    })
}

/// One anime's relations, kept a week like AniList's other answers.
async fn relations_of(state: &AppState, id: i64) -> AppResult<Option<Node>> {
    // 3: with how long each relation runs, which tells an advert.
    let key = format!("anilist:relations:3:{id}");
    let cached: Option<(Vec<u8>,)> =
        sqlx::query_as("SELECT body FROM tmdb_cache WHERE cache_key = ? AND expires_at > ?")
            .bind(&key)
            .bind(Utc::now().stamp())
            .fetch_optional(&state.pool)
            .await?;
    if let Some(body) = cached.and_then(|(b,)| crate::tmdb::unpack(&b)) {
        return Ok(relations::node_of(&body));
    }
    let api = crate::anilist::Api::public(state);
    let data = api
        .graphql("", relations::QUERY, json!({ "id": id }))
        .await?;
    let media = data["Media"].clone();
    if media["id"].as_i64() != Some(id) {
        return Ok(None);
    }
    let now = Utc::now();
    sqlx::query(
        "INSERT INTO tmdb_cache (cache_key, body, fetched_at, expires_at) VALUES (?, ?, ?, ?)
         ON CONFLICT (cache_key) DO UPDATE SET
            body = excluded.body, fetched_at = excluded.fetched_at,
            expires_at = excluded.expires_at",
    )
    .bind(&key)
    .bind(crate::tmdb::pack(&media))
    .bind(now.stamp())
    .bind((now + Duration::days(RELATIONS_DAYS)).stamp())
    .execute(&state.pool)
    .await?;
    Ok(relations::node_of(&media))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_kind_with_no_ids_gets_no_branch() {
        let q = items_query(&["tv/1396".to_string()]);
        assert!(q.contains("VALUES ?tt { \"1396\" }"));
        assert!(!q.contains("?tm {"));
        let both = items_query(&["tv/1396".to_string(), "movie/559969".to_string()]);
        assert!(both.contains("UNION"));
    }

    #[test]
    fn a_universe_keyword_names_one() {
        assert!(names_a_universe("marvel cinematic universe (mcu)"));
        assert!(names_a_universe("dc extended universe (dceu)"));
        assert!(names_a_universe("monsterverse"));
        assert!(!names_a_universe("parallel universe"));
        assert!(!names_a_universe("superhero"));
        assert!(!names_a_universe("universe"));
        assert_eq!(
            keyword_name("marvel cinematic universe (mcu)"),
            "Marvel Cinematic Universe"
        );
    }

    #[test]
    fn wikidata_rows_become_items_with_their_links() {
        let row =
            |item: &str, tt: &str, p: &str, o: &str, ott: Option<&str>, label: Option<&str>| {
                let mut r = json!({
                    "item": { "value": format!("http://www.wikidata.org/entity/{item}") },
                    "tt": { "value": tt },
                    "p": { "value": format!("http://www.wikidata.org/prop/direct/{p}") },
                    "o": { "value": format!("http://www.wikidata.org/entity/{o}") },
                });
                if let Some(id) = ott {
                    r["ott"] = json!({ "value": id });
                }
                if let Some(l) = label {
                    r["oLabel"] = json!({ "value": l });
                }
                r
            };
        let items = read_items(&[
            row(
                "Q14925221",
                "60059",
                "P144",
                "Q1079",
                Some("1396"),
                Some("Breaking Bad"),
            ),
            row(
                "Q14925221",
                "60059",
                "P8345",
                "Q113461786",
                None,
                Some("Breaking Bad"),
            ),
            row(
                "Q14925221",
                "60059",
                "P31",
                "Q5398426",
                None,
                Some("Television series"),
            ),
        ]);
        assert_eq!(items.len(), 1);
        let bcs = &items[0];
        assert_eq!(bcs.tmdb.as_deref(), Some("tv/60059"));
        assert_eq!(bcs.based_on[0].tmdb.as_deref(), Some("tv/1396"));
        assert_eq!(bcs.franchises, ["Q113461786"]);
        assert_eq!(bcs.types, ["television series"]);
    }
}
