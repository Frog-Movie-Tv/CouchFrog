//! Every event's one badge: Opening Night, for watching the title in its
//! first days (`crate::awards::events` decides who earns it).
//!
//! Its picture is the title's poster in a gold ring, drawn once when the
//! event is made and kept in the badge's row like a badge drawn by hand,
//! because the event itself is taken away a week after release and the
//! badge stays with whoever holds it. About 1.5 MB a badge, a few a year.

use chrono::Utc;
use image::imageops::{self, FilterType};
use resvg::tiny_skia::{
    Color, FillRule, FilterQuality, GradientStop, LinearGradient, Paint, PathBuilder, Pattern,
    Pixmap, Point, RadialGradient, Shader, SpreadMode, Stroke, Transform,
};

use super::records::EventRow;
use crate::badges::{LARGE_PIXELS, SMALL_PIXELS};
use crate::catalog::{self, TitleRow};
use crate::clock::Stamp;
use crate::error::AppResult;
use crate::state::AppState;

/// The badge's name and the line under it.
pub fn words(name: &str, title: &str, opens: &str, season: Option<i64>) -> (String, String) {
    const LEAD: &str = "Opening Night: ";
    let room = crate::badges::NAME_MAX - LEAD.chars().count();
    let short = if name.chars().count() <= room {
        name.to_string()
    } else {
        let cut: String = name.chars().take(room - 1).collect();
        format!("{}…", cut.trim_end())
    };
    let about = match (opens, season) {
        ("cinemas", _) => format!("Saw {title} while it was in cinemas."),
        (_, Some(s)) if s > 1 => format!("Watched season {s} of {title} in its first three days."),
        _ => format!("Watched {title} in its first three days."),
    };
    let about = if about.chars().count() > crate::badges::DESCRIPTION_MAX {
        match opens {
            "cinemas" => "Saw it while it was in cinemas.",
            _ => "Watched it in its first three days.",
        }
        .to_string()
    } else {
        about
    };
    (format!("{LEAD}{short}"), about)
}

/// "#5dff9b" as a colour.
fn hex(s: &str) -> Option<Color> {
    let s = s.trim().strip_prefix('#')?;
    if s.len() != 6 {
        return None;
    }
    let v = u32::from_str_radix(s, 16).ok()?;
    Some(Color::from_rgba8(
        (v >> 16) as u8,
        (v >> 8) as u8,
        v as u8,
        255,
    ))
}

fn stop(at: f32, rgb: u32) -> GradientStop {
    GradientStop::new(
        at,
        Color::from_rgba8((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8, 255),
    )
}

fn paint(shader: Shader<'_>) -> Paint<'_> {
    Paint {
        shader,
        anti_alias: true,
        ..Paint::default()
    }
}

/// The poster, cut to a square `side` pixels across from its upper middle,
/// where a poster's faces and title usually are.
fn cover(poster: &[u8], side: u32) -> Option<Pixmap> {
    let img = image::load_from_memory(poster).ok()?.to_rgba8();
    let (w, h) = img.dimensions();
    if w == 0 || h == 0 {
        return None;
    }
    let scale = side as f32 / w.min(h) as f32;
    let (rw, rh) = (
        ((w as f32 * scale).ceil() as u32).max(side),
        ((h as f32 * scale).ceil() as u32).max(side),
    );
    let resized = imageops::resize(&img, rw, rh, FilterType::Triangle);
    let x = (rw - side) / 2;
    let y = ((rh - side) as f32 * 0.3) as u32;
    let mut square = imageops::crop_imm(&resized, x, y, side, side).to_image();
    // tiny-skia keeps colours multiplied by their alpha.
    for p in square.pixels_mut() {
        let a = p[3] as u16;
        for c in 0..3 {
            p[c] = ((p[c] as u16 * a + 127) / 255) as u8;
        }
    }
    let size = resvg::tiny_skia::IntSize::from_wh(side, side)?;
    Pixmap::from_vec(square.into_raw(), size)
}

/// The badge, `side` pixels across: a gold ring, a thin ring in the event's
/// colour, and the poster inside. Without a poster the inside is the
/// event's colour alone.
pub fn draw(poster: Option<&[u8]>, accent: &str, side: u32) -> Option<Vec<u8>> {
    let mut pm = Pixmap::new(side, side)?;
    let s = side as f32 / 1024.0;
    let c = 512.0 * s;
    let accent = hex(accent).unwrap_or(Color::from_rgba8(122, 92, 255, 255));

    let ring = PathBuilder::from_circle(c, c, 502.0 * s)?;
    let gold = LinearGradient::new(
        Point::from_xy(0.15 * side as f32, 0.05 * side as f32),
        Point::from_xy(0.85 * side as f32, 0.95 * side as f32),
        vec![
            stop(0.0, 0xfff3b8),
            stop(0.33, 0xf2c444),
            stop(0.66, 0xa8740c),
            stop(1.0, 0xffe07a),
        ],
        SpreadMode::Pad,
        Transform::identity(),
    )?;
    pm.fill_path(
        &ring,
        &paint(gold),
        FillRule::Winding,
        Transform::identity(),
        None,
    );

    // The event's colour, just inside the gold.
    let band = PathBuilder::from_circle(c, c, 452.0 * s)?;
    pm.fill_path(
        &band,
        &paint(Shader::SolidColor(accent)),
        FillRule::Winding,
        Transform::identity(),
        None,
    );

    let r = 436.0 * s;
    let disc = PathBuilder::from_circle(c, c, r)?;
    let d = (2.0 * r).round() as u32;
    let inside = poster.and_then(|p| cover(p, d));
    match &inside {
        Some(cover) => {
            let off = c - d as f32 / 2.0;
            let pattern = Pattern::new(
                cover.as_ref(),
                SpreadMode::Pad,
                FilterQuality::Bicubic,
                1.0,
                Transform::from_translate(off, off),
            );
            pm.fill_path(
                &disc,
                &paint(pattern),
                FillRule::Winding,
                Transform::identity(),
                None,
            );
        }
        None => {
            let mut deep = accent;
            deep.apply_opacity(0.55);
            pm.fill_path(
                &disc,
                &paint(Shader::SolidColor(Color::from_rgba8(15, 20, 30, 255))),
                FillRule::Winding,
                Transform::identity(),
                None,
            );
            pm.fill_path(
                &disc,
                &paint(Shader::SolidColor(deep)),
                FillRule::Winding,
                Transform::identity(),
                None,
            );
        }
    }

    // A little dark at the edge, so the poster sits inside the ring.
    if let Some(vignette) = RadialGradient::new(
        Point::from_xy(c, c),
        Point::from_xy(c, c),
        r,
        vec![
            GradientStop::new(0.72, Color::from_rgba8(0, 0, 0, 0)),
            GradientStop::new(1.0, Color::from_rgba8(0, 0, 0, 110)),
        ],
        SpreadMode::Pad,
        Transform::identity(),
    ) {
        pm.fill_path(
            &disc,
            &paint(vignette),
            FillRule::Winding,
            Transform::identity(),
            None,
        );
    }
    let rim = Stroke {
        width: 10.0 * s,
        ..Stroke::default()
    };
    pm.stroke_path(
        &disc,
        &paint(Shader::SolidColor(Color::from_rgba8(60, 40, 4, 140))),
        &rim,
        Transform::identity(),
        None,
    );
    pm.encode_png().ok()
}

/// The colour an event's badge is drawn in.
pub fn accent_of(event: &EventRow, title: &TitleRow) -> String {
    event
        .accent
        .clone()
        .unwrap_or_else(|| catalog::parse_accent(title.accent_json.as_deref()).accent)
}

/// (id, has its pictures, kept by an administrator)
type BadgeRow = (i64, bool, bool);

/// Make sure an event has its badge, pictures and all. A title whose poster
/// cannot be fetched right now waits for the worker's next minute; one with
/// no poster at all gets the plain badge.
pub async fn ensure(state: &AppState, event: &EventRow, title_id: i64) -> AppResult<()> {
    let pool = &state.pool;
    let key = super::badge_key(&event.slug);
    let row: Option<BadgeRow> =
        sqlx::query_as("SELECT id, length(large) > 0, rule_kept FROM badge WHERE rule = ?")
            .bind(&key)
            .fetch_optional(pool)
            .await?;
    let title = catalog::get_title(pool, title_id).await?;
    let name = event.name.as_deref().unwrap_or(&title.name);
    let (badge_name, about) = words(name, &title.name, event.opens(), event.season);
    if let Some((id, true, kept)) = row {
        // Drawn already; its line follows the rule, unless an administrator
        // wrote their own.
        if !kept {
            sqlx::query("UPDATE badge SET description = ? WHERE id = ? AND description != ?")
                .bind(&about)
                .bind(id)
                .bind(&about)
                .execute(pool)
                .await?;
        }
        return Ok(());
    }
    let poster = match title.poster_path.as_deref() {
        Some(path) => match crate::images::cached_image(state, "w500", path).await {
            Ok((_, bytes)) => Some(bytes),
            Err(e) => {
                tracing::debug!(event = %event.slug, error = %e, "its poster is not here yet");
                return Ok(());
            }
        },
        None => None,
    };
    let accent = accent_of(event, &title);
    let (large, small) = {
        let poster = poster.clone();
        tokio::task::spawn_blocking(move || {
            (
                draw(poster.as_deref(), &accent, LARGE_PIXELS),
                draw(poster.as_deref(), &accent, SMALL_PIXELS),
            )
        })
        .await
        .unwrap_or((None, None))
    };
    let (Some(large), Some(small)) = (large, small) else {
        tracing::warn!(event = %event.slug, "its badge could not be drawn");
        return Ok(());
    };
    // The editor starts from the original: the poster, else the drawing.
    let (original, mime) = match &poster {
        Some(p) => (
            p.clone(),
            crate::images::sniff(p).unwrap_or("image/jpeg").to_string(),
        ),
        None => (large.clone(), "image/png".to_string()),
    };
    let now = Utc::now().stamp();
    match row {
        Some((id, _, kept)) => {
            sqlx::query(
                "UPDATE badge
                    SET large = ?, small = ?, original = ?, original_mime = ?,
                        name = CASE WHEN ? THEN name ELSE ? END,
                        description = CASE WHEN ? THEN description ELSE ? END,
                        updated_at = ?
                  WHERE id = ?",
            )
            .bind(&large)
            .bind(&small)
            .bind(&original)
            .bind(&mime)
            .bind(kept)
            .bind(&badge_name)
            .bind(kept)
            .bind(&about)
            .bind(&now)
            .bind(id)
            .execute(pool)
            .await?;
        }
        None => {
            let (taken,): (bool,) =
                sqlx::query_as("SELECT EXISTS (SELECT 1 FROM badge WHERE name = ? COLLATE NOCASE)")
                    .bind(&badge_name)
                    .fetch_one(pool)
                    .await?;
            let badge_name = if taken {
                // Two events of one name: the second says its year.
                let year = event.release_day.as_deref().unwrap_or("").get(..4);
                let short = format!("{} {}", badge_name, year.unwrap_or("2"));
                short.chars().take(crate::badges::NAME_MAX).collect()
            } else {
                badge_name
            };
            sqlx::query(
                "INSERT INTO badge (name, description, large, small, original, original_mime,
                                    settings_json, created_at, updated_at, rule)
                 VALUES (?, ?, ?, ?, ?, ?, '{}', ?, ?, ?)",
            )
            .bind(&badge_name)
            .bind(&about)
            .bind(&large)
            .bind(&small)
            .bind(&original)
            .bind(&mime)
            .bind(&now)
            .bind(&now)
            .bind(&key)
            .execute(pool)
            .await?;
        }
    }
    tracing::info!(event = %event.slug, "its badge is drawn");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn poster() -> Vec<u8> {
        let img = image::RgbImage::from_fn(200, 300, |x, y| {
            image::Rgb([(x % 255) as u8, (y % 255) as u8, 120])
        });
        let mut out = std::io::Cursor::new(Vec::new());
        image::DynamicImage::ImageRgb8(img)
            .write_to(&mut out, image::ImageFormat::Jpeg)
            .unwrap();
        out.into_inner()
    }

    #[test]
    fn a_badge_is_drawn_at_the_sizes_a_badge_is_kept_at() {
        let p = poster();
        for (side, max) in [
            (LARGE_PIXELS, crate::badges::LARGE_MAX_BYTES),
            (SMALL_PIXELS, crate::badges::SMALL_MAX_BYTES),
        ] {
            let png = draw(Some(&p), "#5dff9b", side).expect("drawn");
            assert!(crate::badges::check_picture(&png, side, max).is_ok());
        }
        let plain = draw(None, "not a colour", SMALL_PIXELS).expect("drawn without a poster");
        assert_eq!(crate::badges::png_size(&plain), Some((128, 128)));
        assert!(draw(Some(b"not a picture"), "#fff", SMALL_PIXELS).is_some());
    }

    #[test]
    fn its_words_fit_a_badge() {
        let (name, about) = words("Doomsday", "Avengers: Doomsday", "cinemas", None);
        assert_eq!(name, "Opening Night: Doomsday");
        assert_eq!(about, "Saw Avengers: Doomsday while it was in cinemas.");
        let (name, _) = words(
            "A Very Long Name For A Film Indeed",
            "A Very Long Name For A Film Indeed",
            "cinemas",
            None,
        );
        assert!(crate::badges::check_name(&name).is_ok(), "{name}");
        let (_, about) = words("Severance", "Severance", "season", Some(3));
        assert_eq!(
            about,
            "Watched season 3 of Severance in its first three days."
        );
        let (_, about) = words("x", &"y".repeat(200), "streaming", None);
        assert!(crate::badges::check_description(Some(&about)).is_ok());
    }
}
