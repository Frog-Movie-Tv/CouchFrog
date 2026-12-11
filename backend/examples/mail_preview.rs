//! DEVELOPMENT ONLY. Writes the email a notification becomes, as a page to
//! open in a browser, so a change to how letters look can be seen without a
//! mail relay. The pictures a letter carries as attachments are put in the
//! page itself.
//!
//!   APP_URL=https://example.org cargo run --example mail_preview -- <out.html> \
//!     [episode|recommendation|follow|together|badge] [cover file] [face file]
use base64::Engine;
use frog::announce::Announcement;
use frog::inbox::{self, subject_for};
use frog::mail::Picture;
use serde_json::json;

fn picture(path: Option<String>, round: bool) -> anyhow::Result<Option<Picture>> {
    let Some(path) = path else { return Ok(None) };
    let bytes = std::fs::read(&path)?;
    let mime = frog::images::sniff(&bytes)
        .unwrap_or("image/jpeg")
        .to_string();
    Ok(Some(Picture { bytes, mime, round }))
}

fn inline(html: String, name: &str, picture: &Option<Picture>) -> String {
    let Some(p) = picture else { return html };
    let data = base64::engine::general_purpose::STANDARD.encode(&p.bytes);
    html.replace(
        &format!("cid:{name}"),
        &format!("data:{};base64,{data}", p.mime),
    )
}

fn main() -> anyhow::Result<()> {
    let mut args = std::env::args().skip(1);
    let out = args.next().unwrap_or_else(|| "mail-preview.html".into());
    let kind = args.next().unwrap_or_else(|| "episode".into());
    let cover_file = args.next();
    let face_file = args.next();

    let title = "Severance";
    let (push, kind_const, who) = match kind.as_str() {
        "recommendation" => (
            json!({ "title": title, "body": "Zjef recommends it · You will love the finale" }),
            inbox::RECOMMENDATION,
            Some("Zjef"),
        ),
        "follow" => (
            json!({ "title": "Zjef followed you", "body": "See what they are watching." }),
            inbox::FOLLOW,
            Some("Zjef"),
        ),
        "together" => (
            json!({ "title": title, "body": "Zjef watched 3 episodes of Severance with you" }),
            inbox::TOGETHER,
            Some("Zjef"),
        ),
        "badge" => (
            json!({ "title": "You earned Binge Starter", "body": "Three episodes of one show in a day" }),
            inbox::BADGE,
            None,
        ),
        _ => (
            Announcement {
                episode_ids: vec![1],
                title_id: 42,
                name: title.into(),
                film: false,
                picture: None,
                episodes: vec![(2, 4, Some("Woe's Hollow".into()))],
            }
            .payload(),
            inbox::EPISODE,
            None,
        ),
    };
    let (mut subject, mut letter) = inbox::letter(&push);
    let about_title = matches!(kind_const, "recommendation" | "together" | "episode");
    if let Some(better) = subject_for(kind_const, about_title.then_some(title), who, 1) {
        subject = better;
    }
    if kind_const == inbox::RECOMMENDATION {
        letter.paragraphs.push(
            inbox::shortened(
                "Mark leads a team of office workers whose memories have been surgically \
                 divided between their work and personal lives. When a mysterious colleague \
                 appears outside of work, it begins a journey to discover the truth about their jobs.",
                220,
            )
            .unwrap_or_default(),
        );
    }
    if about_title {
        letter.cover = picture(cover_file.clone(), false)?;
    }
    letter.face = match kind_const {
        "follow" => picture(cover_file, true)?,
        "together" => picture(face_file, true)?,
        "badge" => picture(cover_file, false)?,
        _ => None,
    };

    let mark =
        base64::engine::general_purpose::STANDARD.encode(include_bytes!("../assets/mail-mark.png"));
    let html = letter
        .html()
        .replace("cid:mark", &format!("data:image/png;base64,{mark}"));
    let html = inline(inline(html, "cover", &letter.cover), "face", &letter.face);
    std::fs::write(&out, html)?;
    println!(
        "Subject: {subject}\n\n{}\n\nwritten to {out}",
        letter.text()
    );
    Ok(())
}
