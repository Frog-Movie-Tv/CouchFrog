//! DEVELOPMENT ONLY. Writes the email a new-episode notification becomes, as
//! a page to open in a browser, so a change to how letters look can be seen
//! without a mail relay. The mark the letter carries as an attachment is put
//! in the page itself.
//!
//!   APP_URL=https://example.org cargo run --example mail_preview -- <out.html>
use base64::Engine;
use frog::announce::Announcement;

fn main() -> anyhow::Result<()> {
    let out = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "mail-preview.html".into());
    let episode = Announcement {
        episode_ids: vec![1],
        title_id: 42,
        name: "Severance".into(),
        film: false,
        picture: Some("/backdrop.jpg".into()),
        episodes: vec![(2, 4, Some("Woe's Hollow".into()))],
    };
    let (subject, letter) = frog::inbox::letter(&episode.payload());
    let mark =
        base64::engine::general_purpose::STANDARD.encode(include_bytes!("../assets/mail-mark.png"));
    let html = letter
        .html()
        .replace("cid:mark", &format!("data:image/png;base64,{mark}"));
    std::fs::write(&out, html)?;
    println!(
        "Subject: {subject}\n\n{}\n\nwritten to {out}",
        letter.text()
    );
    Ok(())
}
