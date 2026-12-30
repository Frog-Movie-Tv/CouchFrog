use unicode_normalization::char::is_combining_mark;
use unicode_normalization::UnicodeNormalization;

/// A name with case and accents taken out, for matching what someone types:
/// "pokemon" finds "Pokémon", "shippuden" finds "Shippūden". SQLite only folds
/// ASCII case, so titles keep this beside their name and the library filter
/// compares the folded term against it.
///
/// Compatibility decomposition also turns full-width letters and circled
/// digits into plain ones. A few letters are distinct rather than accented,
/// so decomposition leaves them alone; those are spelled out the way people
/// type them on a keyboard without them.
pub fn fold(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.nfkd() {
        if is_combining_mark(c) {
            continue;
        }
        match c {
            'ø' | 'Ø' => out.push('o'),
            'æ' | 'Æ' => out.push_str("ae"),
            'œ' | 'Œ' => out.push_str("oe"),
            'ß' | 'ẞ' => out.push_str("ss"),
            'đ' | 'Đ' | 'ð' | 'Ð' => out.push('d'),
            'ł' | 'Ł' => out.push('l'),
            'þ' | 'Þ' => out.push_str("th"),
            'ı' => out.push('i'),
            _ => out.extend(c.to_lowercase()),
        }
    }
    out
}

/// What a title is found by: its name and its original name, folded.
pub fn search_name(name: &str, original_name: Option<&str>) -> String {
    match original_name {
        Some(original) if original != name => fold(&format!("{name}\n{original}")),
        _ => fold(name),
    }
}

/// A name as search compares it: folded, "&" read as "and", punctuation gone.
/// "Tom & Jerry" and "tom and jerry" are the same words.
pub fn words(s: &str) -> Vec<String> {
    fold(&s.replace('&', " and "))
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_string)
        .collect()
}

/// How closely a name answers what was typed, best first. Used for every kind
/// of result, so a title and a person are measured the same way.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Closeness {
    /// The same words.
    Exact,
    /// The name starts with what was typed.
    Starts,
    /// Every word typed is in the name, the last perhaps still being typed.
    AllWords,
    /// It shares something with the query, or a provider has its reasons.
    Loose,
}

/// Words that name a printing of a manga, not the manga: "vagabond
/// omnibus", "berserk deluxe edition", "one piece 3-in-1", "naruto vol 3".
const PRINTING: [&str; 14] = [
    "omnibus",
    "vizbig",
    "deluxe",
    "edition",
    "perfect",
    "master",
    "collector's",
    "collectors",
    "3-in-1",
    "2-in-1",
    "box",
    "set",
    "vol",
    "volume",
];

/// What a search for a printing asks AniList: the name without the words
/// that name the printing ("vagabond omnibus" is Vagabond), and without a
/// volume's number after them. A name of nothing else is left as typed.
pub fn work_named(term: &str) -> String {
    let words: Vec<&str> = term.split_whitespace().collect();
    let kept: Vec<&str> = words
        .iter()
        .enumerate()
        .filter(|(at, w)| {
            let w = w.trim_matches(|c: char| !c.is_alphanumeric() && c != '-' && c != '\'');
            let lower = w.to_lowercase();
            let number_after_volume = lower.chars().all(|c| c.is_ascii_digit())
                && *at > 0
                && matches!(
                    words[at - 1].to_lowercase().trim_end_matches('.'),
                    "vol" | "volume"
                );
            !PRINTING.contains(&lower.trim_end_matches('.')) && !number_after_volume
        })
        .map(|(_, w)| *w)
        .collect();
    if kept.is_empty() || kept.len() == words.len() {
        term.to_string()
    } else {
        kept.join(" ")
    }
}

/// `typed` is `words` of the query.
pub fn closeness(name: &str, typed: &[String]) -> Closeness {
    let as_split = closeness_of(words(name), typed);
    // "Omniscient Reader's Viewpoint" typed without its apostrophe: the
    // name read with "reader's" as one word, "readers", answers too.
    if as_split != Closeness::Exact && name.contains(['\'', '\u{2019}']) {
        let joined: String = name
            .chars()
            .filter(|c| !matches!(c, '\'' | '\u{2019}'))
            .collect();
        return as_split.min(closeness_of(words(&joined), typed));
    }
    as_split
}

fn closeness_of(have: Vec<String>, typed: &[String]) -> Closeness {
    if typed.is_empty() {
        return Closeness::Loose;
    }
    // "#LikeMe" typed as "like me", "Spider-Man" as "spiderman": a name run
    // together or pulled apart is still that name.
    if have == typed || have.concat() == typed.concat() {
        return Closeness::Exact;
    }
    let (last, whole) = typed.split_last().expect("not empty");
    let leads = have.len() >= typed.len()
        && have.iter().zip(whole).all(|(a, b)| a == b)
        && have[typed.len() - 1].starts_with(last.as_str());
    if leads {
        return Closeness::Starts;
    }
    // "and" joins names rather than being one of them.
    let wanted = |w: &&String| w.as_str() != "and";
    let found = whole.iter().filter(wanted).all(|w| have.contains(w))
        && (last == "and" || have.iter().any(|h| h.starts_with(last.as_str())));
    if found {
        Closeness::AllWords
    } else {
        Closeness::Loose
    }
}

/// Whether the bytes hold a figure dash, en dash, em dash or bar (U+2012 to
/// U+2015, `E2 80 92` to `E2 80 95`). A byte search, because every API
/// answer is asked this and most hold none.
pub fn has_long_dash(bytes: &[u8]) -> bool {
    let mut rest = bytes;
    while let Some(at) = rest.iter().position(|&b| b == 0xE2) {
        if rest.get(at + 1) == Some(&0x80) && matches!(rest.get(at + 2), Some(0x92..=0x95)) {
            return true;
        }
        rest = &rest[at + 1..];
    }
    false
}

/// Text as the site shows it: no en or em dash anywhere (the owner's rule,
/// 2026-12-30), whoever wrote it. A range keeps its shape ("1–3" is "1-3",
/// "A – B" is "A - B"); an em dash set tight between two words gets room
/// ("word—word" is "word - word"), or it would read as one hyphenated word.
/// What Frog keeps is never changed, only what it answers.
pub fn plain_dashes(text: &str) -> std::borrow::Cow<'_, str> {
    if !has_long_dash(text.as_bytes()) {
        return std::borrow::Cow::Borrowed(text);
    }
    let mut out = String::with_capacity(text.len() + 8);
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\u{2012}' | '\u{2013}' => out.push('-'),
            '\u{2014}' | '\u{2015}' => {
                if out.chars().next_back().is_some_and(char::is_alphanumeric) {
                    out.push(' ');
                }
                out.push('-');
                if chars.peek().is_some_and(|n| n.is_alphanumeric()) {
                    out.push(' ');
                }
            }
            _ => out.push(c),
        }
    }
    std::borrow::Cow::Owned(out)
}

#[cfg(test)]
mod tests {

    #[test]
    fn a_long_dash_is_shown_as_a_hyphen() {
        assert_eq!(
            plain_dashes("Mission: Impossible \u{2013} The Final Reckoning"),
            "Mission: Impossible - The Final Reckoning"
        );
        assert_eq!(plain_dashes("S1 E1\u{2013}E3"), "S1 E1-E3");
        assert_eq!(plain_dashes("Part 8\u{2014}JoJolion"), "Part 8 - JoJolion");
        assert_eq!(plain_dashes("one \u{2014} two"), "one - two");
        assert_eq!(plain_dashes("\"\u{2014}\""), "\"-\"");
        // Nothing to change costs nothing, and other marks stay.
        let plain = "Spider-Man\u{2019}s caf\u{e9} \u{2026}";
        assert!(matches!(plain_dashes(plain), std::borrow::Cow::Borrowed(_)));
    }

    #[test]
    fn a_name_answers_without_its_apostrophe() {
        let typed = words("omniscient readers viewpoint");
        assert_eq!(
            closeness("Omniscient Reader\u{2019}s Viewpoint", &typed),
            Closeness::Exact
        );
        let typed = words("enders game");
        assert_eq!(closeness("Ender's Game", &typed), Closeness::Exact);
        let typed = words("ender's game");
        assert_eq!(closeness("Ender's Game", &typed), Closeness::Exact);
    }

    use super::*;

    #[test]
    fn a_printing_asks_for_its_work() {
        assert_eq!(work_named("Vagabond Omnibus"), "Vagabond");
        assert_eq!(work_named("berserk deluxe edition"), "berserk");
        assert_eq!(work_named("one piece vol. 3"), "one piece");
        assert_eq!(work_named("naruto 3-in-1"), "naruto");
        assert_eq!(work_named("dune"), "dune");
        assert_eq!(work_named("omnibus"), "omnibus");
    }

    fn close(name: &str, typed: &str) -> Closeness {
        closeness(name, &words(typed))
    }

    #[test]
    fn an_ampersand_is_the_word_and() {
        assert_eq!(close("Tom and Jerry", "Tom & Jerry"), Closeness::Exact);
        assert_eq!(close("Tom & Jerry", "tom and jerry"), Closeness::Exact);
        assert_eq!(
            close("Tom & Jerry Kids Show", "tom & jerry"),
            Closeness::Starts
        );
        assert_eq!(
            close("The Tom and Jerry Show", "Tom & Jerry"),
            Closeness::AllWords
        );
        assert_eq!(close("Tom Pittman", "Tom & Jerry"), Closeness::Loose);
    }

    #[test]
    fn the_last_word_may_still_be_being_typed() {
        assert_eq!(close("Interstellar", "inters"), Closeness::Starts);
        assert_eq!(close("Breaking Bad", "bad bre"), Closeness::AllWords);
        assert_eq!(close("Pokémon", "pokemon"), Closeness::Exact);
        assert_eq!(close("Anything", ""), Closeness::Loose);
    }

    #[test]
    fn a_name_run_together_or_pulled_apart_is_the_same_name() {
        assert_eq!(close("#LikeMe", "#like me"), Closeness::Exact);
        assert_eq!(close("#LikeMe", "likeme"), Closeness::Exact);
        assert_eq!(close("Spider-Man", "spiderman"), Closeness::Exact);
        assert_eq!(close("Dead Like Me", "like me"), Closeness::AllWords);
    }

    #[test]
    fn accents_and_case_fall_away() {
        assert_eq!(fold("Pokémon"), "pokemon");
        assert_eq!(fold("Naruto Shippūden"), "naruto shippuden");
        assert_eq!(fold("SHIPPUDEN"), "shippuden");
        assert_eq!(fold("Amélie"), "amelie");
        assert_eq!(fold("Søren & Æsir, Straße"), "soren & aesir, strasse");
        assert_eq!(fold("Ｆｕｌｌ ①"), "full 1");
        assert_eq!(fold("Breaking Bad"), "breaking bad");
    }

    #[test]
    fn the_original_name_is_searchable_too() {
        assert_eq!(
            search_name("Spirited Away", Some("千と千尋の神隠し")),
            format!("spirited away\n{}", fold("千と千尋の神隠し"))
        );
        assert_eq!(search_name("Dark", Some("Dark")), "dark");
        assert_eq!(search_name("Dark", None), "dark");
    }
}
