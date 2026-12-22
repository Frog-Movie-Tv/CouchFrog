//! Which chapters each volume of a manga holds, read from Wikipedia's
//! chapter lists. Pure: wikitext in, volumes out.
//!
//! A list is a row of `{{Graphic novel list}}` templates, one per volume,
//! with its number and its chapters. The chapters are written many ways: a
//! numbered list that says where it starts (One Piece), a number before each
//! name (Monster), only a range ("Chapters 1–6", Fruits Basket), or names
//! alone (Berserk).
//!
//! A reader's place is ticked from this, so a list counts only when it adds
//! up (`decide`): volumes from 1 with none missing, each starting at the
//! chapter after the last one's end, and, for a manga that is over, as many
//! volumes and about as many chapters as AniList counts. Anything less says
//! nothing, and the manga is followed by its chapters alone.

use crate::text;

/// The chapters of one volume.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Span {
    pub volume: i64,
    pub first: i64,
    pub last: i64,
}

/// A manga as a list is checked against it.
#[derive(Debug, Clone, Default)]
pub struct Manga {
    pub names: Vec<String>,
    pub authors: Vec<String>,
    /// AniList's totals, given once a manga is over.
    pub chapters: Option<i64>,
    pub volumes: Option<i64>,
}

/// A page of Wikipedia: its title, redirects followed, and its wikitext.
#[derive(Debug, Clone)]
pub struct Page {
    pub title: String,
    pub text: String,
}

/// A stretch of a volume's chapters, in the order they stand.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Listed {
    /// Numbered: the first and the last.
    Numbered(i64, i64),
    /// Named only: how many.
    Named(i64),
    /// Lines that hold several chapters each, so nothing can be counted.
    Unclear,
}

/// A volume's row: its number and its chapters.
type Row = (i64, Vec<Listed>);

// --- wikitext ----------------------------------------------------------------------

/// Wikitext without its comments and references.
fn plain(text: &str) -> String {
    let cut = |text: &str, open: &str, close: &str| -> String {
        let mut out = String::with_capacity(text.len());
        let mut rest = text;
        while let Some(at) = rest.find(open) {
            out.push_str(&rest[..at]);
            let tail = &rest[at..];
            // `<ref name="x" />` closes itself.
            let own = (open == "<ref")
                .then(|| tail.find('>').filter(|e| tail[..*e].ends_with('/')))
                .flatten()
                .map(|e| e + 1);
            match own.or_else(|| tail.find(close).map(|e| e + close.len())) {
                Some(end) => rest = &tail[end..],
                None => return out,
            }
        }
        out.push_str(rest);
        out
    };
    cut(&cut(text, "<!--", "-->"), "<ref", "</ref>")
}

/// Where the template that opens at the start of `text` closes, past its
/// braces.
fn closes(text: &str) -> Option<usize> {
    let bytes = text.as_bytes();
    let (mut depth, mut i) = (0usize, 0usize);
    while i + 1 < bytes.len() {
        match &bytes[i..i + 2] {
            b"{{" => {
                depth += 1;
                i += 2;
            }
            b"}}" => {
                depth = depth.saturating_sub(1);
                i += 2;
                if depth == 0 {
                    return Some(i);
                }
            }
            _ => i += 1,
        }
    }
    None
}

/// Every template of one of these names, as what stands between its braces.
fn templates<'a>(text: &'a str, names: &[&str]) -> Vec<&'a str> {
    let mut out = Vec::new();
    let mut from = 0;
    while let Some(at) = text[from..].find("{{") {
        let start = from + at;
        let tail = &text[start..];
        let name_end = tail[2..]
            .find(['|', '}', '\n'])
            .map_or(tail.len(), |e| e + 2);
        let name = tail[2..name_end].trim().to_lowercase();
        from = start + 2;
        if names.contains(&name.as_str()) {
            if let Some(end) = closes(tail) {
                out.push(&tail[2..end - 2]);
                from = start + end;
            }
        }
    }
    out
}

/// A template's parameters, as (name, value); an unnamed one has no name.
fn params(body: &str) -> Vec<(Option<String>, String)> {
    let bytes = body.as_bytes();
    let (mut depth, mut start) = (0i32, 0usize);
    let mut parts: Vec<&str> = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'{' | b'[' => depth += 1,
            b'}' | b']' => depth -= 1,
            b'|' if depth <= 0 => {
                parts.push(&body[start..i]);
                start = i + 1;
            }
            _ => {}
        }
        i += 1;
    }
    parts.push(&body[start..]);
    parts
        .into_iter()
        .skip(1)
        .map(|part| match part.split_once('=') {
            Some((key, value))
                if !key.trim().is_empty()
                    && key
                        .trim()
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || c == ' ' || c == '_') =>
            {
                (Some(key.trim().to_lowercase()), value.trim().to_string())
            }
            _ => (None, part.trim().to_string()),
        })
        .collect()
}

// --- a volume's chapters -----------------------------------------------------------

/// One line of a chapter list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Line {
    Numbered(i64, i64),
    /// Not one of the counted chapters: a bonus, an extra, a "12.5".
    Extra,
    Named,
}

/// Words that open a line that is not one of the counted chapters.
const EXTRAS: [&str; 18] = [
    "extra",
    "extras",
    "bonus",
    "special",
    "specials",
    "omake",
    "side",
    "afterword",
    "preface",
    "introduction",
    "author",
    "one-shot",
    "oneshot",
    "gaiden",
    "short",
    "appendix",
    "notes",
    "postscript",
];

/// Digits at the start of `text`, and what follows them.
fn number(text: &str) -> Option<(i64, &str)> {
    let end = text
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(text.len());
    Some((text[..end].parse().ok()?, &text[end..]))
}

/// What a line's opening says: "001. Name", "Chapter 12: Name", "Mission:
/// 1–5", "Extra Mission: 1".
fn line(text: &str) -> Line {
    let text = text.trim_start_matches(|c: char| "*#:;' ".contains(c) || c.is_whitespace());
    // Bleach counts a flashback backwards, "-108" to "-97".
    if text.starts_with(['-', '−', '–']) {
        return Line::Extra;
    }
    let word_end = text
        .find(|c: char| !(c.is_alphabetic() || c == '-'))
        .unwrap_or(text.len());
    let word = text[..word_end].to_lowercase();
    if EXTRAS.contains(&word.as_str()) {
        return Line::Extra;
    }
    // One word at most stands before the number.
    let rest = text[word_end..].trim_start_matches(|c: char| " .:#№\u{a0}".contains(c));
    let Some((first, after)) = number(rest) else {
        return Line::Named;
    };
    let mut chars = after.chars();
    match chars.next() {
        Some('.') if chars.next().is_some_and(|c| c.is_ascii_digit()) => return Line::Extra,
        Some(c) if c.is_alphanumeric() => return Line::Named,
        _ => {}
    }
    let dash = after.trim_start();
    let to = dash
        .strip_prefix(['–', '-', '—', '−', '~'])
        .or_else(|| dash.strip_prefix("&ndash;"))
        .or_else(|| dash.strip_prefix("to "));
    match to.and_then(|t| number(t.trim_start())) {
        Some((last, _)) if last >= first => Line::Numbered(first, last),
        _ => Line::Numbered(first, first),
    }
}

/// Whether a chapter's name holds a range, "The Golden Age (2–6)": several
/// chapters on one line, so counting lines counts wrong.
fn holds_several(text: &str) -> bool {
    let mut rest = text;
    while let Some(at) = rest.find(|c: char| c.is_ascii_digit()) {
        let Some((_, after)) = number(&rest[at..]) else {
            return false;
        };
        // "2,000 Years" is one number; "2, 3" are two.
        let dash = after
            .trim_start()
            .strip_prefix(['–', '-', '〜', '~', '&'])
            .or_else(|| after.strip_prefix(", "));
        if dash.is_some_and(|t| t.trim_start().starts_with(|c: char| c.is_ascii_digit())) {
            return true;
        }
        rest = after;
    }
    false
}

/// What a volume's chapter lists, one per column, come to.
fn listed(columns: &[String]) -> Vec<Listed> {
    let mut out: Vec<Listed> = Vec::new();
    // Neighbours join, so a volume of single numbers is one stretch.
    let mut add = |next: Listed| match (out.last_mut(), next) {
        (Some(Listed::Numbered(_, last)), Listed::Numbered(a, b)) if a == *last + 1 => *last = b,
        (Some(Listed::Named(n)), Listed::Named(m)) => *n += m,
        _ => out.push(next),
    };
    for column in columns {
        let lists = templates(column, &["numbered list", "ordered list", "#invoke:list"]);
        for list in &lists {
            let params = params(list);
            let start = params
                .iter()
                .find(|(k, _)| k.as_deref() == Some("start"))
                .and_then(|(_, v)| number(v))
                .map_or(1, |(n, _)| n);
            let items = params
                .iter()
                .filter(|(k, v)| {
                    !v.is_empty()
                        && k.as_deref()
                            .is_none_or(|k| k.chars().all(|c| c.is_ascii_digit()))
                        && v != "ordered"
                })
                .count() as i64;
            if items > 0 {
                add(Listed::Numbered(start, start + items - 1));
            }
        }
        if !lists.is_empty() {
            continue;
        }
        // `<li value="8">`: the first says where the list starts.
        if let Some(at) = column.find("<li value") {
            let start = column[at + 9..]
                .find(|c: char| c.is_ascii_digit())
                .and_then(|d| number(&column[at + 9 + d..]))
                .map(|(n, _)| n);
            // Naruto opens only the first with one, the rest with a "#".
            let hashes = column
                .lines()
                .filter(|l| l.trim().starts_with('#') && !l.trim()[1..].starts_with(['#', ':']))
                .count();
            let items = column.matches("<li").count().max(hashes) as i64;
            if let Some(start) = start {
                add(Listed::Numbered(start, start + items - 1));
                continue;
            }
        }
        for text in column.lines().map(str::trim) {
            let bullet = text.starts_with(['*', '#', ':']);
            // "Pages 1–6" also stands without a bullet.
            let word = text.split(' ').next().unwrap_or_default().to_lowercase();
            if !bullet && !["chapter", "chapters", "page", "pages"].contains(&word.as_str()) {
                continue;
            }
            match line(text) {
                Line::Numbered(a, b) => add(Listed::Numbered(a, b)),
                Line::Extra => {}
                Line::Named if !bullet => {}
                Line::Named if holds_several(text) => add(Listed::Unclear),
                Line::Named => add(Listed::Named(1)),
            }
        }
    }
    out
}

/// Volumes that stand together on a page.
struct Run {
    /// Under a heading of its own for the novels: The Apothecary Diaries'
    /// come before its manga.
    novel: bool,
    rows: Vec<Row>,
}

/// Whether the last heading before `at` is the novels'.
fn under_novels(text: &str, at: usize) -> bool {
    let heading = text[..at]
        .lines()
        .rev()
        .find(|l| l.starts_with("==") && l.trim_end().ends_with("=="))
        .unwrap_or_default()
        .to_lowercase();
    heading.contains("novel") && !heading.contains("graphic") && !heading.contains("manga")
}

/// A page's volumes as they stand, as runs: a page also lists a sequel, a
/// spin-off or another edition, each starting its numbers over.
fn runs(texts: &[&str]) -> Vec<Run> {
    let mut out: Vec<Run> = Vec::new();
    for text in texts {
        let mut fresh = true;
        let text = plain(text);
        for body in templates(&text, &["graphic novel list", "graphic novel list/sublist"]) {
            let params = params(body);
            let Some((volume, _)) = params
                .iter()
                .find(|(k, _)| k.as_deref() == Some("volumenumber"))
                .and_then(|(_, v)| number(v))
            else {
                continue;
            };
            let columns: Vec<String> = params
                .iter()
                .filter(|(k, v)| {
                    !v.is_empty() && k.as_deref().is_some_and(|k| k.starts_with("chapterlist"))
                })
                .map(|(_, v)| v.clone())
                .collect();
            // A volume 0 stands apart from the run.
            if volume == 0 {
                continue;
            }
            let row = (volume, listed(&columns));
            match out.last_mut() {
                Some(run) if !fresh && run.rows.last().is_some_and(|(v, _)| volume > *v) => {
                    run.rows.push(row)
                }
                _ => out.push(Run {
                    novel: under_novels(&text, body.as_ptr() as usize - text.as_ptr() as usize),
                    rows: vec![row],
                }),
            }
            fresh = false;
        }
    }
    out
}

// --- which pages, and whether they add up --------------------------------------------

/// A name's words, without the cross Wikipedia writes as × and AniList as x.
fn words(name: &str) -> String {
    text::words(name)
        .into_iter()
        .filter(|w| w != "x")
        .collect::<Vec<_>>()
        .concat()
}

/// The work a list page is of: "List of One Piece chapters (1–186)" is One
/// Piece's. `None` for a page that is no such list.
fn list_of(title: &str) -> Option<&str> {
    let rest = title
        .strip_prefix("List of ")
        .or_else(|| title.strip_prefix("Lists of "))?;
    let end = [" manga chapters", " manga volumes", " chapters", " volumes"]
        .iter()
        .filter_map(|w| rest.find(w))
        .min()?;
    Some(&rest[..end])
}

/// The ways Wikipedia may write a name AniList gives: a straight apostrophe
/// ("Frieren: Beyond Journey's End"), a cross for an x, no
/// brackets, a space after "No.", small letters for capitals, and a saga's
/// part by its own name ("JoJo's Bizarre Adventure: Part 7—Steel Ball Run").
/// Wikipedia's titles are found letter for letter, so each is asked for.
fn spellings(names: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut add = |name: String| {
        if !name.is_empty() && !out.contains(&name) {
            out.push(name);
        }
    };
    for name in names {
        // Signs a title may not hold.
        let name = name
            .replace(['[', ']', '{', '}', '|', '#', '<', '>'], "")
            .replace(['’', '‘'], "'");
        let name = name.trim();
        add(name.to_string());
        let crossed = name
            .replace(" x ", " × ")
            .replace(" X ", " × ")
            .replace("No.", "No. ")
            .replace("  ", " ");
        add(crossed.clone());
        let calm: Vec<String> = crossed
            .split(' ')
            .map(|w| {
                let loud = w.chars().filter(|c| c.is_alphabetic()).count() > 1
                    && !w.chars().any(char::is_lowercase);
                match w.char_indices().nth(1) {
                    Some((at, _)) if loud => format!("{}{}", &w[..at], w[at..].to_lowercase()),
                    _ => w.to_string(),
                }
            })
            .collect();
        add(calm.join(" "));
        if let Some(part) = crate::volumes::part_named(name) {
            add(part);
        }
    }
    out
}

/// The titles a manga's list may have.
pub fn list_titles(names: &[String]) -> Vec<String> {
    spellings(names)
        .iter()
        .flat_map(|n| {
            [
                format!("List of {n} chapters"),
                format!("List of {n} manga volumes"),
            ]
        })
        .collect()
}

/// A manga known by the name of its article as well: "Frieren: Beyond
/// Journey's End" is told on the page "Frieren", which opens with the whole
/// name in bold. A spin-off's name also leads to the main work's page, but
/// does not open it.
pub fn renamed(manga: &Manga, pages: &[Page]) -> Manga {
    let mut manga = manga.clone();
    let ours: Vec<String> = manga.names.iter().map(|n| words(n)).collect();
    for page in pages.iter().filter(|p| list_of(&p.title).is_none()) {
        let own = page.title.split(" (").next().unwrap_or(&page.title);
        if ours.contains(&words(own)) {
            continue;
        }
        let lead = page.text.split("\n==").next().unwrap_or_default();
        let named = lead
            .split("'''''")
            .skip(1)
            .step_by(2)
            .any(|bold| ours.contains(&words(bold)));
        if named {
            manga.names.push(own.to_string());
        }
    }
    manga
}

/// The titles its own article may have.
pub fn article_titles(names: &[String]) -> Vec<String> {
    spellings(names)
        .iter()
        .flat_map(|n| [n.clone(), format!("{n} (manga)")])
        .collect()
}

/// The lists of this manga that pages link to and that were not read yet:
/// an article names its list, and a long list is split over several pages.
pub fn linked(pages: &[Page], manga: &Manga) -> Vec<String> {
    let ours: Vec<String> = manga.names.iter().map(|n| words(n)).collect();
    let mut out: Vec<String> = Vec::new();
    for page in pages {
        let mut rest = page.text.as_str();
        while let Some(at) = rest.find("ist") {
            // "[[List of", "{{Main|List of", "{{:List of", "Lists of".
            let from = at.saturating_sub(1);
            if !rest.is_char_boundary(from) || !rest[from..].starts_with(['L', 'l']) {
                rest = &rest[at + 3..];
                continue;
            }
            let tail = &rest[from..];
            let end = tail
                .find(['|', ']', '}', '#', '\n', '<'])
                .unwrap_or(tail.len());
            let title = tail[..end].trim().replace("&ndash;", "–").replace('_', " ");
            let title = format!("L{}", &title[1..]);
            if list_of(&title).is_some_and(|n| ours.contains(&words(n)))
                && !out.contains(&title)
                && !pages.iter().any(|p| p.title == title)
            {
                out.push(title);
            }
            rest = &rest[at + 3..];
        }
    }
    out
}

/// Whether any page holds a volume at all.
pub fn any_volumes(pages: &[Page]) -> bool {
    pages
        .iter()
        .any(|p| p.text.to_lowercase().contains("{{graphic novel list"))
}

/// Volumes at the end whose chapters nobody has written down yet, or that
/// Wikipedia does not list yet.
const NOT_YET: usize = 3;
/// Numbers a list may leave out inside one volume (Fly Me to the Moon goes
/// from 208 to 210): never between two, where it would be a guess whose they
/// are.
const SKIPPED: i64 = 2;

/// Whether a numbered list is as long as AniList says a finished manga is.
/// AniList counts the extras too (Dorohedoro: 167 numbered chapters, 191 in
/// all), so it may say more; hardly ever less.
fn as_long(ours: i64, theirs: i64) -> bool {
    ours * 100 >= theirs * 85 && ours * 100 <= theirs * 103 + 200
}

/// One run as the volumes of a manga, or why it does not add up.
fn adds_up(run: &[Row], manga: &Manga) -> Result<Vec<Span>, &'static str> {
    let totals = manga.chapters.zip(manga.volumes);
    let mut run = run;
    let mut left = NOT_YET;
    while left > 0
        && run
            .last()
            .is_some_and(|(_, l)| l.is_empty() || l.contains(&Listed::Unclear))
    {
        run = &run[..run.len() - 1];
        left -= 1;
    }
    if run.is_empty() {
        return Err("no chapters");
    }
    if run.iter().enumerate().any(|(i, (v, _))| *v != i as i64 + 1) {
        return Err("volumes missing");
    }
    // Numbers that start over in every volume (20th Century Boys) only count.
    let over_again = run.len() > 1
        && run
            .iter()
            .all(|(_, l)| matches!(l.first(), Some(Listed::Numbered(1, _))));
    // Chapters named and not yet borne out by a number after them.
    let mut counted = over_again;
    let mut spans: Vec<Span> = Vec::with_capacity(run.len());
    let mut last = 0;
    for (volume, chapters) in run {
        let before = last;
        // In this volume, the chapters named since the last number.
        let mut named = 0;
        let shift = if over_again { before } else { 0 };
        let mut zero = false;
        for part in chapters {
            match part {
                Listed::Numbered(a, b) => {
                    let (a, b) = (a + shift, b + shift);
                    // A chapter 0 opens a few manga; later one is an extra.
                    if a == 0 && last + named == 0 {
                        zero = true;
                    } else if a == 0 && b == 0 {
                        continue;
                    } else if a == last + named + 1 {
                        counted = over_again;
                    } else if a > before && b <= last {
                        // The same chapters again, by their other names
                        // (Steel Ball Run gives both the English and the
                        // Japanese ones).
                        continue;
                    } else if a > last + 1 && a <= last + 1 + SKIPPED && last > before {
                        // A number left out between two of one volume's own
                        // says nothing of where the volume ends.
                        counted = over_again;
                    } else if a != last + 1 {
                        return Err("chapters missing");
                    }
                    last = b;
                    named = 0;
                }
                Listed::Named(n) => named += n,
                Listed::Unclear => return Err("chapters not numbered"),
            }
        }
        if named > 0 && (last == before) {
            last += named;
            counted = true;
        }
        if last <= before && !zero {
            return Err("chapters not numbered");
        }
        spans.push(Span {
            volume: *volume,
            first: if zero { 0 } else { before + 1 },
            last,
        });
    }
    let volumes = run.len() as i64;
    match totals {
        // Names alone count only when they come to the very same number.
        Some(all) if counted && (last, volumes) != all => Err("chapters only counted"),
        Some((_, theirs)) if volumes > theirs || volumes < theirs - NOT_YET as i64 => {
            Err("not as many volumes as AniList")
        }
        Some((chapters, theirs)) if volumes == theirs && !as_long(last, chapters) => {
            Err("not as many chapters as AniList")
        }
        // The last volumes may not be listed yet, but nearly all of it is.
        Some((chapters, theirs))
            if volumes < theirs && (last >= chapters || last * 100 < chapters * 80) =>
        {
            Err("not as many chapters as AniList")
        }
        None if counted => Err("chapters only counted"),
        _ => Ok(spans),
    }
}

/// The volumes from the run at `start` on, with the runs that carry it on:
/// a long list is split over several pages, a spin-off's in between.
fn carried_on(runs: &[Run], start: usize) -> Vec<Row> {
    let mut out = runs[start].rows.clone();
    while let Some(next) = runs
        .iter()
        .filter(|r| !r.novel)
        .map(|r| &r.rows)
        .find(|r| r[0].0 > 1 && Some(r[0].0 - 1) == out.last().map(|(v, _)| *v))
    {
        out.extend(next.iter().cloned());
    }
    out
}

/// Which chapters each volume of a manga holds, or why its pages do not say.
pub fn decide(pages: &[Page], manga: &Manga) -> Result<Vec<Span>, &'static str> {
    if pages.is_empty() {
        return Err("no page");
    }
    let ours: Vec<String> = manga.names.iter().map(|n| words(n)).collect();
    let named = |title: &str| {
        let own = title.split(" (").next().unwrap_or(title);
        ours.contains(&words(list_of(title).unwrap_or(own)))
    };
    // Another work of the same name is by someone else.
    let makers: Vec<String> = manga
        .authors
        .iter()
        .flat_map(|a| text::words(a))
        .filter(|w| w.chars().count() >= 3)
        .collect();
    let by_them = |page: &Page| {
        let words = text::words(&page.text);
        makers.iter().any(|m| words.contains(m))
    };
    if !pages.iter().any(by_them) {
        return Err("its author is not named");
    }
    let texts = |only_named: bool| -> Vec<&str> {
        pages
            .iter()
            .filter(|p| !only_named || named(&p.title))
            .map(|p| p.text.as_str())
            .collect()
    };
    let over = manga.chapters.zip(manga.volumes).is_some();
    let mut why = "no volumes";
    for only_named in [true, false] {
        // A page of another name holds it only when the totals say so: Tokyo
        // Ghoul's list has Tokyo Ghoul:re's as well.
        if !only_named && !over {
            break;
        }
        let runs = runs(&texts(only_named));
        for (i, run) in runs.iter().enumerate().filter(|(_, r)| r.rows[0].0 == 1) {
            // The manga of a novel: without totals there is no telling which
            // of its manga a list after the novels is.
            if run.novel {
                if over {
                    continue;
                }
                return Err("a novel's volumes");
            }
            match adds_up(&carried_on(&runs, i), manga) {
                Ok(spans) => return Ok(spans),
                Err(e) if why == "no volumes" => why = e,
                Err(_) => {}
            }
            // One still running has no totals to tell its list from a
            // spin-off's by: only the first is taken.
            if !over {
                break;
            }
        }
    }
    Err(why)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn volume(number: i64, chapters: &str) -> String {
        format!(
            "{{{{Graphic novel list\n | VolumeNumber = {number}\n | OriginalRelDate = May 1, 2001\
             <ref>{{{{cite web|title=Vol. {number}|url=x}}}}</ref>\n{chapters}\n | Summary = 5 men}}}}\n"
        )
    }

    fn manga(chapters: Option<i64>, volumes: Option<i64>) -> Manga {
        Manga {
            names: vec!["Pond".into()],
            authors: vec!["Kentarou Miura".into()],
            chapters,
            volumes,
        }
    }

    fn page(title: &str, volumes: &[String]) -> Page {
        Page {
            title: title.into(),
            text: format!("''Pond'' is by [[Kentaro Miura]].\n{}", volumes.concat()),
        }
    }

    fn ends(spans: &[Span]) -> Vec<(i64, i64)> {
        spans.iter().map(|s| (s.first, s.last)).collect()
    }

    #[test]
    fn every_way_a_volumes_chapters_are_written_is_read() {
        let of = |text: &str| listed(&[text.to_string()]);
        let numbered = |a, b| vec![Listed::Numbered(a, b)];
        assert_eq!(
            of("{{Numbered list|start=9 <!-- x -->\n|{{nihongo|\"A\"|あ|a=b}}\n|\"B [[C|D]]\"\n|\"E\"}}"),
            numbered(9, 11)
        );
        assert_eq!(
            of("{{#invoke:list|ordered|start=5\n|A\n|B}}"),
            numbered(5, 6)
        );
        assert_eq!(of("* 001. {{Nihongo|\"A\"}}\n* 002. \"B\""), numbered(1, 2));
        assert_eq!(of("* Chapter 012: A\n* Chapter 013: B"), numbered(12, 13));
        assert_eq!(of("* Chapters 7–12\n* Bonus Chapter"), numbered(7, 12));
        assert_eq!(of("Pages 1–6 <br/>\nPage 6.5: Miyamura"), numbered(1, 6));
        assert_eq!(of("*Mission: 6–11\n*Extra Mission: 1"), numbered(6, 11));
        assert_eq!(of("* 12. A\n* 12.5. B\n* 13. C"), numbered(12, 13));
        assert_eq!(of("* -108. A\n* 315. B"), numbered(315, 315));
        assert_eq!(
            of("<ol><li value=\"4\">A</li><li>B</li></ol>"),
            numbered(4, 5)
        );
        // Naruto numbers the first and lets a "#" count the rest.
        assert_eq!(
            of("#<li value=\"28\">{{nihongo|\"A\"}}</li>\n#\"B\"\n#\"C\""),
            numbered(28, 30)
        );
        assert_eq!(of("* \"A\"\n* \"B\"\n* \"C\""), [Listed::Named(3)]);
        assert_eq!(
            of("* \"A\"\n* 2. B"),
            [Listed::Named(1), Listed::Numbered(2, 2)]
        );
        assert_eq!(of("* \"The Golden Age (2–6)\""), [Listed::Unclear]);
        assert_eq!(of("* \"To You, in 2,000 Years\""), [Listed::Named(1)]);
        assert!(of("").is_empty());
        // Two columns are one list.
        let two = [
            "{{Numbered list|start=1|A|B}}".to_string(),
            "{{Numbered list|start=3|C}}".to_string(),
        ];
        assert_eq!(listed(&two), numbered(1, 3));
    }

    #[test]
    fn a_name_is_asked_for_as_wikipedia_writes_it() {
        let of = |name: &str| spellings(&[name.to_string()]);
        assert!(of("SPY x FAMILY").contains(&"Spy × Family".to_string()));
        assert!(of("[Oshi no Ko]").contains(&"Oshi no Ko".to_string()));
        assert!(of("Frieren: Beyond Journey’s End")
            .contains(&"Frieren: Beyond Journey's End".to_string()));
        assert!(of("Kaiju No.8").contains(&"Kaiju No. 8".to_string()));
        assert!(of("ONE PIECE").contains(&"One Piece".to_string()));
        assert!(of("JoJo's Bizarre Adventure: Part 7—Steel Ball Run")
            .contains(&"Steel Ball Run".to_string()));
        assert_eq!(of("Berserk"), ["Berserk"]);
    }

    #[test]
    fn a_running_mangas_list_counts_while_it_adds_up() {
        let three = [
            volume(1, "| ChapterList = * Chapters 1–8"),
            volume(
                2,
                "| ChapterListCol1 = * Chapters 9–13\n| ChapterListCol2 = * Chapters 14–17",
            ),
            volume(3, "| ChapterList = "),
        ];
        // `* ` opens its line in Wikipedia; here it follows the sign.
        let list = page("List of Pond chapters", &three);
        assert_eq!(
            ends(&decide(&[list], &manga(None, None)).unwrap()),
            [(1, 8), (9, 17)]
        );
        // A hole in the chapters, and a volume left out.
        let hole = [
            volume(1, "| ChapterList =\n* Chapters 1–8"),
            volume(2, "| ChapterList =\n* Chapters 10–17"),
        ];
        let list = page("List of Pond chapters", &hole);
        assert_eq!(decide(&[list], &manga(None, None)), Err("chapters missing"));
        let left_out = [
            volume(1, "| ChapterList =\n* Chapters 1–8"),
            volume(3, "| ChapterList =\n* Chapters 9–17"),
        ];
        let list = page("List of Pond chapters", &left_out);
        assert_eq!(decide(&[list], &manga(None, None)), Err("volumes missing"));
        // Names alone say nothing of a chapter's number.
        let names = [volume(1, "| ChapterList =\n* \"A\"\n* \"B\"")];
        let list = page("List of Pond chapters", &names);
        assert_eq!(
            decide(&[list], &manga(None, None)),
            Err("chapters only counted")
        );
    }

    #[test]
    fn chapters_named_twice_or_left_out_inside_a_volume_do_not_matter() {
        // Steel Ball Run gives every chapter by its English name, then by
        // its Japanese one.
        let twice = [
            volume(
                1,
                "| ChapterListCol1 =\n* 1. A\n* 2–5. B\n| ChapterListCol2 =\n* 1–3. C\n* 4–5. D",
            ),
            // Fly Me to the Moon goes from 208 to 210.
            volume(2, "| ChapterList =\n* 6. A\n* 8. B"),
            volume(3, "| ChapterList =\n* 9. A"),
        ];
        let list = page("List of Pond chapters", &twice);
        assert_eq!(
            ends(&decide(&[list], &manga(None, None)).unwrap()),
            [(1, 5), (6, 8), (9, 9)]
        );
    }

    #[test]
    fn a_novels_volumes_are_never_its_mangas() {
        let novels = [volume(1, "| ChapterList =\n* Chapters 1–8")];
        let mangas = [volume(1, "| ChapterList =\n* Chapters 1–4")];
        let mut list = page("List of Pond volumes", &[]);
        list.text = format!(
            "By [[Kentaro Miura]]\n== Light novels ==\n{}== Manga ==\n{}",
            novels.concat(),
            mangas.concat()
        );
        // Still running, there is no telling whose manga comes after them.
        assert_eq!(
            decide(std::slice::from_ref(&list), &manga(None, None)),
            Err("a novel's volumes")
        );
        assert_eq!(
            ends(&decide(&[list], &manga(Some(4), Some(1))).unwrap()),
            [(1, 4)]
        );
    }

    #[test]
    fn a_finished_mangas_list_has_to_be_as_long_as_anilist_says() {
        let volumes = [
            volume(1, "| ChapterList =\n* Chapters 1–70"),
            volume(2, "| ChapterList =\n* Chapters 71–139"),
            // The spin-off on the same page.
            volume(1, "| ChapterList =\n* Chapters 1–4"),
        ];
        let list = [page("List of Pond chapters", &volumes)];
        assert_eq!(
            ends(&decide(&list, &manga(Some(141), Some(2))).unwrap()),
            [(1, 70), (71, 139)]
        );
        assert!(decide(&list, &manga(Some(180), Some(2))).is_err());
        assert!(decide(&list, &manga(Some(141), Some(1))).is_err());
        assert!(decide(&list, &manga(Some(141), Some(9))).is_err());
        // Names count beside numbers that bear them out: `#` for the first
        // volume, numbers from the second on.
        let mixed = [
            volume(1, "| ChapterList =\n# \"A\"\n# \"B\""),
            volume(2, "| ChapterList =\n* Chapters 3–9"),
        ];
        let running = manga(None, None);
        let list = [page("List of Pond chapters", &mixed)];
        assert_eq!(ends(&decide(&list, &running).unwrap()), [(1, 2), (3, 9)]);
        let off = [
            mixed[0].clone(),
            volume(2, "| ChapterList =\n* Chapters 4–9"),
        ];
        let list = [page("List of Pond chapters", &off)];
        assert!(decide(&list, &running).is_err());
        // Names alone, when they come to the very same number.
        let names = [
            volume(1, "| ChapterList =\n* \"A\"\n* \"B\""),
            volume(2, "| ChapterList =\n* \"C\""),
        ];
        let list = [page("List of Pond chapters", &names)];
        assert_eq!(
            ends(&decide(&list, &manga(Some(3), Some(2))).unwrap()),
            [(1, 2), (3, 3)]
        );
        assert!(decide(&list, &manga(Some(4), Some(2))).is_err());
    }

    #[test]
    fn a_page_by_someone_else_or_of_another_work_says_nothing() {
        let volumes = [volume(1, "| ChapterList =\n* Chapters 1–8")];
        let mut other = page("List of Pond chapters", &volumes);
        other.text = other.text.replace("Kentaro Miura", "Tim Lebbon");
        assert_eq!(
            decide(&[other], &manga(None, None)),
            Err("its author is not named")
        );
        let list = page("List of Pond of Gluttony chapters", &volumes);
        assert_eq!(decide(&[list], &manga(None, None)), Err("no volumes"));
        assert_eq!(decide(&[], &manga(None, None)), Err("no page"));
    }

    #[test]
    fn a_long_list_is_read_from_its_parts_in_order() {
        let index = Page {
            title: "Lists of Pond chapters".into(),
            text: "[[Kentaro Miura]] * [[List of Pond chapters (9–17)]] \
                   * [[List of Pond chapters (1–8)|1–8]] * [[List of Lake chapters]]"
                .into(),
        };
        let m = manga(None, None);
        assert_eq!(
            linked(std::slice::from_ref(&index), &m),
            [
                "List of Pond chapters (9–17)",
                "List of Pond chapters (1–8)"
            ]
        );
        let parts = [
            index,
            page(
                "List of Pond chapters (9–17)",
                &[volume(2, "| ChapterList =\n* Chapters 9–17")],
            ),
            page(
                "List of Pond chapters (1–8)",
                &[volume(1, "| ChapterList =\n* Chapters 1–8")],
            ),
        ];
        assert_eq!(ends(&decide(&parts, &m).unwrap()), [(1, 8), (9, 17)]);
        // An article of a shorter name counts when it opens with the whole one.
        let article = |lead: &str| Page {
            title: "Pond".into(),
            text: format!("'''''{lead}''''' is a manga.\n== Volumes =="),
        };
        let long = Manga {
            names: vec!["Pond: The Deep End".into()],
            ..Default::default()
        };
        assert_eq!(
            renamed(&long, &[article("Pond: The Deep End")]).names.len(),
            2
        );
        assert_eq!(renamed(&long, &[article("Pond")]).names.len(), 1);
        // Written with a cross on Wikipedia and an x on AniList.
        assert_eq!(words("Spy × Family"), words("SPY x FAMILY"));
    }
}
