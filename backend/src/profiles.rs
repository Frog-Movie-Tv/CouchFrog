//! What a profile shows of one account, to whoever may see it: who it is,
//! what it is watching, what it rated, and its pictures. Whether a viewer
//! may see it at all is `visible`; everything else reads for the one account
//! that answered.

use std::collections::HashMap;

use serde_json::Value;
use sqlx::SqlitePool;

use crate::error::{AppError, AppResult};

/// (id, username, display name, me, has a picture, you follow them, they follow you,
///  locked: only its name and picture are yours to see, you asked to follow)
pub type ListRow = (
    i64,
    String,
    Option<String>,
    bool,
    bool,
    bool,
    bool,
    bool,
    bool,
);

/// How many accounts a search of names answers.
const FOUND_MOST: i64 = 50;

/// How many accounts People lists before anything is typed.
const LISTED_MOST: i64 = 300;

/// Who may see a profile: anyone, anyone signed in, the followers it accepts,
/// the accounts it follows, or nobody else.
pub const VISIBILITIES: [&str; 5] = ["public", "members", "followers", "following", "private"];

/// The parts of a profile its owner may keep to themself.
pub const HIDEABLE: [&str; 3] = ["library", "ratings", "stats"];

/// Whether the viewer `?1` may see account `u`'s profile. One fragment for
/// every place that answers it: the profile itself, finding people, whose
/// watching you see and whom you may recommend to. A block either way
/// (`crate::privacy`) hides each from the other.
pub const SEES: &str = "(u.id = ?1 OR (CASE u.profile_visibility
      WHEN 'public' THEN 1
      WHEN 'members' THEN ?1 <> 0
      WHEN 'followers' THEN EXISTS (SELECT 1 FROM follow sf
                                     WHERE sf.user_id = ?1 AND sf.follows_id = u.id)
      WHEN 'following' THEN EXISTS (SELECT 1 FROM follow sf
                                     WHERE sf.user_id = u.id AND sf.follows_id = ?1)
      ELSE 0 END
      AND NOT EXISTS (SELECT 1 FROM block sb
                       WHERE (sb.user_id = u.id AND sb.blocked_id = ?1)
                          OR (sb.user_id = ?1 AND sb.blocked_id = u.id))))";

/// Whether the viewer `?1` may know account `u` is here and ask to follow it,
/// seen or not. Only an account that accepts its followers, and only to
/// someone signed in, who could ask: any other kept from a viewer answers
/// like one that does not exist.
const ASKABLE: &str = "(u.profile_visibility = 'followers' AND ?1 <> 0
      AND NOT EXISTS (SELECT 1 FROM block sb
                       WHERE (sb.user_id = u.id AND sb.blocked_id = ?1)
                          OR (sb.user_id = ?1 AND sb.blocked_id = u.id)))";

/// Who sees a profile and which parts stay with its owner.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Privacy {
    pub visibility: String,
    pub hides: Vec<String>,
}

impl Privacy {
    /// Whether this part is kept from `viewer`. Never from the owner.
    pub fn keeps(&self, part: &str, owner: i64, viewer: i64) -> bool {
        owner != viewer && self.hides.iter().any(|h| h == part)
    }
}

/// The hidden parts as kept: only those on the list, each once, in its order.
pub fn hides_from(text: &str) -> Vec<String> {
    HIDEABLE
        .iter()
        .filter(|part| text.split(',').any(|h| h.trim() == **part))
        .map(|part| part.to_string())
        .collect()
}

pub async fn privacy(pool: &SqlitePool, user_id: i64) -> AppResult<Privacy> {
    let (visibility, hides): (String, String) =
        sqlx::query_as("SELECT profile_visibility, profile_hides FROM app_user WHERE id = ?")
            .bind(user_id)
            .fetch_one(pool)
            .await?;
    Ok(Privacy {
        visibility,
        hides: hides_from(&hides),
    })
}

/// Who may see the profile. `profile_public` follows, so an older image,
/// which reads only that, shows nothing that is not fully public.
pub async fn set_visibility(pool: &SqlitePool, user_id: i64, visibility: &str) -> AppResult<()> {
    if !VISIBILITIES.contains(&visibility) {
        return Err(AppError::BadRequest(
            "visibility must be public, members, followers, following or private".into(),
        ));
    }
    sqlx::query("UPDATE app_user SET profile_visibility = ?, profile_public = ? WHERE id = ?")
        .bind(visibility)
        .bind(visibility == "public")
        .bind(user_id)
        .execute(pool)
        .await?;
    Ok(())
}

pub async fn set_hides(pool: &SqlitePool, user_id: i64, hides: &[String]) -> AppResult<()> {
    if let Some(odd) = hides.iter().find(|h| !HIDEABLE.contains(&h.as_str())) {
        return Err(AppError::BadRequest(format!("{odd} cannot be hidden")));
    }
    sqlx::query("UPDATE app_user SET profile_hides = ? WHERE id = ?")
        .bind(hides_from(&hides.join(",")).join(","))
        .bind(user_id)
        .execute(pool)
        .await?;
    Ok(())
}

/// The viewer, then every confirmed account whose profile they may see:
/// whom they follow first, then who follows them, then everyone else by
/// name. With `find`, only those whose name holds it, and also those who
/// accept their followers: they can be found, to be asked.
pub async fn listed(pool: &SqlitePool, viewer: i64, find: &str) -> AppResult<Vec<ListRow>> {
    let find = find.trim().to_lowercase().replace(['\\', '%', '_'], "");
    let most = if find.is_empty() {
        LISTED_MOST
    } else {
        FOUND_MOST
    };
    let sql = format!(
        "SELECT u.id, u.username, u.display_name, u.id = ?1,
                EXISTS (SELECT 1 FROM user_image i WHERE i.user_id = u.id AND i.kind = 'avatar'),
                EXISTS (SELECT 1 FROM follow f WHERE f.user_id = ?1 AND f.follows_id = u.id),
                EXISTS (SELECT 1 FROM follow f WHERE f.user_id = u.id AND f.follows_id = ?1),
                NOT {SEES},
                EXISTS (SELECT 1 FROM follow_request r
                         WHERE r.user_id = ?1 AND r.follows_id = u.id)
           FROM app_user u
          WHERE u.disabled = 0 AND ({SEES} OR (?2 <> '' AND {ASKABLE}))
            AND (u.id = ?1 OR u.email_verified_at IS NOT NULL)
            AND (?2 = ''
                 OR lower(u.username) LIKE '%' || ?2 || '%'
                 OR lower(COALESCE(u.display_name, '')) LIKE '%' || ?2 || '%')
          ORDER BY u.id = ?1 DESC, 6 DESC, 7 DESC, u.username COLLATE NOCASE
          LIMIT ?3"
    );
    Ok(sqlx::query_as(sqlx::AssertSqlSafe(sql))
        .bind(viewer)
        .bind(find)
        .bind(most)
        .fetch_all(pool)
        .await?)
}

/// (id, username, created_at, profile_public, display name, bio, banner backdrop, pins)
pub type UserRow = (
    i64,
    String,
    String,
    bool,
    Option<String>,
    Option<String>,
    Option<String>,
    String,
);

/// The account behind a name, when this viewer may see its profile. One
/// they may not see, or a switched-off one, answers exactly like one that
/// does not exist.
pub async fn visible(pool: &SqlitePool, viewer: i64, username: &str) -> AppResult<UserRow> {
    let sql = format!(
        "SELECT u.id, u.username, u.created_at, u.profile_visibility = 'public', u.display_name,
                u.bio, u.banner_backdrop, u.pins_json
           FROM app_user u
          WHERE u.username = ?2 COLLATE NOCASE AND u.disabled = 0
            AND (u.email_verified_at IS NOT NULL OR u.id = ?1)
            AND {SEES}"
    );
    let found: Option<UserRow> = sqlx::query_as(sqlx::AssertSqlSafe(sql))
        .bind(viewer)
        .bind(username)
        .fetch_optional(pool)
        .await?;
    found.ok_or_else(|| AppError::NotFound("no such profile".into()))
}

/// (id, username, display name, its picture's time)
pub type LockedRow = (i64, String, Option<String>, Option<String>);

/// The account behind a name this viewer may ask to follow and not see yet:
/// its name and picture, nothing more. Anyone else answers like a missing one.
pub async fn locked(pool: &SqlitePool, viewer: i64, username: &str) -> AppResult<LockedRow> {
    let sql = format!(
        "SELECT u.id, u.username, u.display_name,
                (SELECT i.updated_at FROM user_image i
                  WHERE i.user_id = u.id AND i.kind = 'avatar')
           FROM app_user u
          WHERE u.username = ?2 COLLATE NOCASE AND u.disabled = 0
            AND u.email_verified_at IS NOT NULL
            AND {ASKABLE} AND NOT {SEES}"
    );
    let found: Option<LockedRow> = sqlx::query_as(sqlx::AssertSqlSafe(sql))
        .bind(viewer)
        .bind(username)
        .fetch_optional(pool)
        .await?;
    found.ok_or_else(|| AppError::NotFound("no such profile".into()))
}

/// The colours a profile can wear, by name only: their values live in the
/// app (`lib/profile-colours.ts`), one for light themes and one for dark.
pub const COLOURS: [&str; 10] = [
    "frog", "teal", "blue", "violet", "pink", "red", "orange", "amber", "brown", "grey",
];
pub const SHADES: [&str; 3] = ["light", "medium", "dark"];

/// A colour and shade as sent: an empty colour clears both, a colour alone
/// takes the medium shade, and anything off the list is refused.
pub fn check_colour(
    color: Option<&str>,
    shade: Option<&str>,
) -> AppResult<(Option<String>, Option<String>)> {
    let refuse = || AppError::BadRequest("That colour is not one on offer.".into());
    let shade = shade.map(str::trim).filter(|s| !s.is_empty());
    if shade.is_some_and(|s| !SHADES.contains(&s)) {
        return Err(refuse());
    }
    match color.map(str::trim) {
        Some("") => Ok((None, None)),
        Some(c) if COLOURS.contains(&c) => Ok((
            Some(c.to_string()),
            Some(shade.unwrap_or("medium").to_string()),
        )),
        Some(_) => Err(refuse()),
        None => Ok((None, shade.map(str::to_string))),
    }
}

/// How tall a banner across the top is; full shows the whole picture.
pub const HEIGHTS: [&str; 3] = ["short", "tall", "full"];

/// One word from `allowed`, or nothing for an empty one (the default).
pub fn check_choice(value: &str, allowed: &[&str], what: &str) -> AppResult<Option<String>> {
    let value = value.trim();
    if value.is_empty() {
        return Ok(None);
    }
    if allowed.contains(&value) {
        Ok(Some(value.to_string()))
    } else {
        Err(AppError::BadRequest(format!(
            "That {what} is not one on offer."
        )))
    }
}

/// How a profile looks, as its owner set it.
#[derive(Debug, Default, Clone, serde::Serialize)]
pub struct Look {
    /// "x% y%": the banner's first position, from before the band had its own.
    pub banner_position: Option<String>,
    /// "x% y%": which band shows across the top. Nothing means the first one.
    pub banner_top_position: Option<String>,
    pub profile_color: Option<String>,
    pub profile_shade: Option<String>,
    /// "short", "tall" or "full"; nothing is short.
    pub banner_height: Option<String>,
}

/// (banner position, colour, shade, height, top position)
type LookRow = (
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
);

// `app_user.banner_layout` is retired and read by nothing: a banner only goes
// across the top, so a row that still says "vertical" is drawn that way too.
pub async fn look(pool: &SqlitePool, user_id: i64) -> AppResult<Look> {
    let (banner_position, profile_color, profile_shade, banner_height, banner_top_position): LookRow =
        sqlx::query_as(
            "SELECT banner_position, profile_color, profile_shade, banner_height,
                    banner_top_position
               FROM app_user WHERE id = ?",
        )
        .bind(user_id)
        .fetch_one(pool)
        .await?;
    Ok(Look {
        banner_position,
        banner_top_position,
        profile_color,
        profile_shade,
        banner_height,
    })
}

/// (kind, title id, name, poster_path, rating)
pub type CardRow = (String, i64, String, Option<String>, Option<f64>);

/// Everything a profile page shows of one account.
pub struct Facts {
    pub look: Look,
    /// Films and shows under way.
    pub watching: Vec<CardRow>,
    /// Manga and books under way: the reading half, shown on its own.
    pub reading: Vec<CardRow>,
    pub favourites: Vec<CardRow>,
    pub recent: Vec<CardRow>,
    /// Pinned titles, in the order chosen, skipping any no longer tracked.
    pub pinned: Vec<CardRow>,
    /// Films, episodes, the library, genres and streaks, computed by the
    /// stats page's own definitions (`stats::figures`), so the two agree.
    pub figures: crate::stats::Figures,
    /// Chapters and issues read, of every manga and comic in the library:
    /// the reading half, counted apart as Stats counts it.
    pub chapters: i64,
    /// Pages read, of every book (`catalog::PAGES_EACH`).
    pub pages: i64,
    /// Titles marked favourite, films, shows and manga alike.
    pub favourites_count: i64,
    /// (kind, updated_at) of each picture uploaded.
    pub images: Vec<(String, String)>,
}

pub async fn facts(pool: &SqlitePool, user_id: i64, pins_json: &str) -> AppResult<Facts> {
    let look = look(pool, user_id).await?;

    let under_way = |kinds: &'static str| {
        format!(
            "SELECT t.kind, t.id, t.name, t.poster_path, l.rating
               FROM library_entry l JOIN title t ON t.id = l.title_id
              WHERE l.user_id = ? AND l.status = 'watching' AND t.kind IN {kinds}
              ORDER BY l.updated_at DESC LIMIT 18"
        )
    };
    let watching: Vec<CardRow> = sqlx::query_as(sqlx::AssertSqlSafe(under_way("('movie', 'tv')")))
        .bind(user_id)
        .fetch_all(pool)
        .await?;
    let mut reading: Vec<CardRow> =
        sqlx::query_as(sqlx::AssertSqlSafe(under_way("('manga', 'book', 'comic')")))
            .bind(user_id)
            .fetch_all(pool)
            .await?;
    let mut favourites: Vec<CardRow> = sqlx::query_as(
        "SELECT t.kind, t.id, t.name, t.poster_path, l.rating
           FROM library_entry l JOIN title t ON t.id = l.title_id
          WHERE l.user_id = ? AND l.favourite = 1
          ORDER BY l.rating IS NULL, l.rating DESC, l.updated_at DESC LIMIT 18",
    )
    .bind(user_id)
    .fetch_all(pool)
    .await?;
    let recent: Vec<CardRow> = sqlx::query_as(
        "SELECT t.kind, t.id, t.name, t.poster_path, l.rating
           FROM watch_event w
           JOIN title t ON t.id = w.title_id
           JOIN library_entry l ON l.title_id = t.id AND l.user_id = w.user_id
          WHERE w.user_id = ? AND w.undated = 0
          GROUP BY t.id
          ORDER BY MAX(w.watched_at) DESC LIMIT 18",
    )
    .bind(user_id)
    .fetch_all(pool)
    .await?;

    let mut pinned = pinned(pool, user_id, pins_json).await?;
    let covers = crate::volumes::covers::on(pool, user_id, None).await?;
    for row in reading.iter_mut().chain(&mut favourites).chain(&mut pinned) {
        if let Some(cover) = covers.get(&row.1) {
            row.3 = Some(cover.clone());
        }
    }

    let figures = crate::stats::figures(pool, user_id).await?;
    let (chapters, pages): (i64, i64) = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT COALESCE(SUM(CASE WHEN t.kind <> 'book' THEN l.progress END), 0),
                CAST(COALESCE(ROUND(SUM(CASE WHEN t.kind = 'book'
                                             THEN l.progress * {} END)), 0) AS INTEGER)
           FROM library_entry l
           JOIN title t ON t.id = l.title_id
          WHERE l.user_id = ? AND t.kind IN ('manga', 'book', 'comic')",
        crate::catalog::PAGES_EACH
    )))
    .bind(user_id)
    .fetch_one(pool)
    .await?;
    let (favourites_count,): (i64,) =
        sqlx::query_as("SELECT COUNT(*) FROM library_entry WHERE user_id = ? AND favourite = 1")
            .bind(user_id)
            .fetch_one(pool)
            .await?;
    let images: Vec<(String, String)> =
        sqlx::query_as("SELECT kind, updated_at FROM user_image WHERE user_id = ?")
            .bind(user_id)
            .fetch_all(pool)
            .await?;

    Ok(Facts {
        look,
        watching,
        reading,
        favourites,
        recent,
        pinned,
        figures,
        chapters,
        pages,
        favourites_count,
        images,
    })
}

/// Pinned titles, in the order chosen, skipping any no longer in the library.
pub async fn pinned(pool: &SqlitePool, user_id: i64, pins_json: &str) -> AppResult<Vec<CardRow>> {
    let pins: Vec<i64> = serde_json::from_str::<Vec<Value>>(pins_json)
        .unwrap_or_default()
        .iter()
        .filter_map(|p| p["title_id"].as_i64())
        .collect();
    let mut pinned = Vec::new();
    for title_id in crate::tmdb::models::unique_by(pins, |id| *id) {
        let row: Option<CardRow> = sqlx::query_as(
            "SELECT t.kind, t.id, t.name, t.poster_path, l.rating
               FROM library_entry l JOIN title t ON t.id = l.title_id
              WHERE l.user_id = ? AND t.id = ?",
        )
        .bind(user_id)
        .bind(title_id)
        .fetch_optional(pool)
        .await?;
        pinned.extend(row);
    }
    Ok(pinned)
}

/// How many chapters a manga has, as its title keeps it.
pub async fn chapter_count(pool: &SqlitePool, title_id: i64) -> AppResult<(i64, bool)> {
    let (total, by_page): (Option<i64>, bool) = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {}, {} FROM title t WHERE t.id = ?",
        crate::catalog::READ_TOTAL,
        crate::catalog::BY_PAGE
    )))
    .bind(title_id)
    .fetch_one(pool)
    .await?;
    Ok((total.unwrap_or(0), by_page))
}

/// (kind, id, name, poster, status, rating)
pub type RatedRow = (String, i64, String, Option<String>, String, Option<f64>);

/// Everything an account rated, and every season rating it has, by title:
/// (title, season, first episode, rating).
pub async fn rated(
    pool: &SqlitePool,
    user_id: i64,
) -> AppResult<(Vec<RatedRow>, Vec<(i64, i64, i64, f64)>)> {
    let seasons: Vec<(i64, i64, i64, f64)> = sqlx::query_as(
        "SELECT title_id, season_number, first_episode, rating FROM season_rating
          WHERE user_id = ? ORDER BY title_id, season_number, first_episode",
    )
    .bind(user_id)
    .fetch_all(pool)
    .await?;
    let rows: Vec<RatedRow> = sqlx::query_as(
        "SELECT t.kind, t.id, t.name, t.poster_path, l.status, l.rating
           FROM library_entry l JOIN title t ON t.id = l.title_id
          WHERE l.user_id = ?
            AND (l.rating IS NOT NULL
                 OR EXISTS (SELECT 1 FROM season_rating s
                             WHERE s.user_id = l.user_id AND s.title_id = l.title_id))",
    )
    .bind(user_id)
    .fetch_all(pool)
    .await?;
    Ok((rows, seasons))
}

/// (kind, name, poster) of each title, by Frog's id.
pub async fn titles_by_id(
    pool: &SqlitePool,
    ids: &[i64],
) -> AppResult<HashMap<i64, (String, String, Option<String>)>> {
    let mut titles = HashMap::new();
    for chunk in ids.chunks(400) {
        let marks = vec!["?"; chunk.len()].join(", ");
        let sql = format!("SELECT id, kind, name, poster_path FROM title WHERE id IN ({marks})");
        let mut q =
            sqlx::query_as::<_, (i64, String, String, Option<String>)>(sqlx::AssertSqlSafe(sql));
        for id in chunk {
            q = q.bind(id);
        }
        for (id, kind, name, poster) in q.fetch_all(pool).await? {
            titles.insert(id, (kind, name, poster));
        }
    }
    Ok(titles)
}

/// A profile picture or banner: (mime, bytes, updated_at).
pub async fn picture(
    pool: &SqlitePool,
    user_id: i64,
    kind: &str,
) -> AppResult<Option<(String, Vec<u8>, String)>> {
    Ok(sqlx::query_as(
        "SELECT mime, bytes, updated_at FROM user_image WHERE user_id = ? AND kind = ?",
    )
    .bind(user_id)
    .bind(kind)
    .fetch_optional(pool)
    .await?)
}

#[cfg(test)]
mod tests {
    use super::{check_colour, hides_from, Privacy};

    #[test]
    fn hidden_parts_are_only_those_on_the_list_each_once() {
        assert_eq!(
            hides_from("stats,library,stats, ratings,diary"),
            ["library", "ratings", "stats"]
        );
        assert!(hides_from("").is_empty());
        let p = Privacy {
            visibility: "public".into(),
            hides: vec!["library".into()],
        };
        assert!(p.keeps("library", 1, 2));
        assert!(!p.keeps("library", 1, 1), "never from the owner");
        assert!(!p.keeps("ratings", 1, 2));
    }

    #[test]
    fn only_colours_on_the_list_are_kept() {
        assert_eq!(
            check_colour(Some("teal"), None).unwrap(),
            (Some("teal".into()), Some("medium".into()))
        );
        assert_eq!(
            check_colour(Some("frog"), Some("dark")).unwrap(),
            (Some("frog".into()), Some("dark".into()))
        );
        assert_eq!(check_colour(Some(""), Some("dark")).unwrap(), (None, None));
        assert_eq!(
            check_colour(None, Some("light")).unwrap(),
            (None, Some("light".into()))
        );
        assert!(check_colour(Some("#ff0000"), None).is_err());
        assert!(check_colour(Some("Teal"), None).is_err());
        assert!(check_colour(Some("teal"), Some("pale")).is_err());
    }

    #[test]
    fn a_banner_takes_only_the_heights_offered() {
        use super::{check_choice, HEIGHTS};
        assert_eq!(check_choice(" ", &HEIGHTS, "height").unwrap(), None);
        assert!(check_choice("huge", &HEIGHTS, "height").is_err());
        assert_eq!(
            check_choice("full", &HEIGHTS, "height").unwrap(),
            Some("full".into())
        );
        assert!(check_choice("Full", &HEIGHTS, "height").is_err());
    }
}
