//! Sending email: the link that confirms an address, and notifications for
//! accounts that asked for them by email.
//!
//! Every email is a `Letter`: plain text for any reader, and the same words
//! as HTML in the site's own look, with the frog sent inside the email so it
//! shows without loading anything from the site (`assets/mail-mark.png`,
//! drawn by `npm run icons`). A notification's pictures (the title's cover,
//! a person's picture, a badge) travel the same way: an address would not
//! load behind Cloudflare Access, for a profile only members may see, or in
//! a reader that blocks pictures from the web.
//!
//! Over SMTP, so any relay does, free ones included (Oracle Cloud's Email
//! Delivery is SMTP). `SMTP_URL` names it, with its login, in lettre's form:
//! `smtps://user:password@smtp.example.com:465`, or `smtp://…:587?tls=required`
//! for STARTTLS. `MAIL_FROM` is who it comes from. Without both, nothing is
//! sent and a new account counts as confirmed at once (`Mail::configured`),
//! which is what a laptop or a test wants and is said at startup.
//!
//! The address carries a password, so it is never printed: not in a log, not
//! in a config dump, not in an error.

use lettre::message::{header::ContentType, Attachment, Mailbox, MultiPart, SinglePart};
use lettre::{AsyncSmtpTransport, AsyncTransport, Message, Tokio1Executor};

use std::sync::{Arc, Mutex};

use crate::error::{AppError, AppResult};

#[derive(Clone)]
pub struct Mail {
    transport: Transport,
    from: Mailbox,
}

#[derive(Clone)]
enum Transport {
    Smtp(AsyncSmtpTransport<Tokio1Executor>),
    /// Kept instead of sent, for tests, which read the link back out of it.
    Outbox(Outbox),
}

/// Every email a test relay was given, oldest first.
pub type Outbox = Arc<Mutex<Vec<Sent>>>;

/// One email as it would have gone out.
#[derive(Debug, Clone)]
pub struct Sent {
    pub to: String,
    pub subject: String,
    /// The plain-text part.
    pub body: String,
    pub html: String,
    /// The pictures sent inside it, by their names in the HTML (`cid:`).
    pub inline: Vec<String>,
}

/// The frog at the top of every email, attached inline.
const MARK: &[u8] = include_bytes!("../assets/mail-mark.png");

/// What an email says: a heading, a few short paragraphs, at most one button
/// and a quiet line at the foot.
#[derive(Debug, Clone, Default)]
pub struct Letter {
    pub heading: String,
    pub paragraphs: Vec<String>,
    /// The one thing to do: its label and address.
    pub button: Option<(String, String)>,
    pub footnote: Option<String>,
    /// The title a notification is about, as its cover beside the words.
    pub cover: Option<Picture>,
    /// Who or what it is about, above the heading: a person's picture
    /// (round) or a badge (as drawn).
    pub face: Option<Picture>,
}

/// A picture sent inside the email.
#[derive(Clone)]
pub struct Picture {
    pub bytes: Vec<u8>,
    pub mime: String,
    /// A person's picture is cut round; a badge keeps its own shape.
    pub round: bool,
}

impl std::fmt::Debug for Picture {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Picture")
            .field("mime", &self.mime)
            .field("bytes", &self.bytes.len())
            .finish()
    }
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

impl Letter {
    /// The words alone, for a reader that shows no HTML.
    pub fn text(&self) -> String {
        let mut out = vec![self.heading.clone()];
        out.extend(self.paragraphs.iter().cloned());
        if let Some((label, href)) = &self.button {
            out.push(format!("{label}: {href}"));
        }
        if let Some(foot) = &self.footnote {
            out.push(foot.clone());
        }
        out.join("\n\n")
    }

    /// The same words in the site's look: a dark glass card, the wordmark in
    /// two colours and one blue button. Tables and inline styles, because
    /// that is all mail readers agree on.
    pub fn html(&self) -> String {
        let (first, second) = crate::brand::NAME.split_at(
            crate::brand::NAME[1..]
                .find(|c: char| c.is_uppercase())
                .map(|i| i + 1)
                .unwrap_or(crate::brand::NAME.len()),
        );
        let paragraphs: String = self
            .paragraphs
            .iter()
            .map(|p| {
                format!(
                    r#"<p style="margin:0 0 14px;font-size:15px;line-height:1.55;color:#c9cedb">{}</p>"#,
                    escape(p)
                )
            })
            .collect();
        let button = self
            .button
            .as_ref()
            .map(|(label, href)| {
                let href = escape(href);
                format!(
                    r#"<table role="presentation" cellspacing="0" cellpadding="0" style="margin:22px 0 6px"><tr><td style="border-radius:999px;background:#3893fa;box-shadow:0 8px 22px -8px #3893fa"><a href="{href}" style="display:inline-block;padding:13px 26px;font-size:15px;font-weight:700;color:#ffffff;text-decoration:none;border-radius:999px">{label}</a></td></tr></table>
<p style="margin:14px 0 0;font-size:12px;line-height:1.5;color:#7d8496">Or open this address: <a href="{href}" style="color:#8fb8ff;word-break:break-all">{href}</a></p>"#,
                    label = escape(label)
                )
            })
            .unwrap_or_default();
        let foot = self
            .footnote
            .as_ref()
            .map(|f| {
                format!(
                    r#"<p style="margin:18px 0 0;font-size:12px;line-height:1.5;color:#7d8496">{}</p>"#,
                    escape(f)
                )
            })
            .unwrap_or_default();
        let face = self
            .face
            .as_ref()
            .map(|f| {
                // A person reads as a small round picture; a badge is the
                // point of its email, so it is drawn larger, in its own shape.
                let (side, radius) = if f.round { (56, "50%") } else { (88, "0") };
                format!(
                    r#"<img src="cid:face" width="{side}" height="{side}" alt="" style="display:block;width:{side}px;height:{side}px;border:0;border-radius:{radius};margin:0 0 16px">"#
                )
            })
            .unwrap_or_default();
        let words = format!(
            r#"{face}<h1 style="margin:0 0 14px;font-size:22px;line-height:1.25;font-weight:800;color:#f4f6fb">{heading}</h1>
{paragraphs}"#,
            heading = escape(&self.heading),
        );
        // The cover stands beside the words, as a poster does on a shelf,
        // rather than over them: a poster across the card would fill a phone.
        let top = match &self.cover {
            Some(_) => format!(
                r#"<table role="presentation" width="100%" cellspacing="0" cellpadding="0"><tr>
<td width="120" valign="top" style="width:120px;padding:0 20px 0 0;vertical-align:top"><img src="cid:cover" width="120" alt="" style="display:block;width:120px;height:auto;border:0;border-radius:12px"></td>
<td valign="top" style="vertical-align:top">{words}</td>
</tr></table>"#
            ),
            None => words,
        };
        format!(
            r#"<!DOCTYPE html>
<html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><meta name="color-scheme" content="dark"><meta name="supported-color-schemes" content="dark"><title>{title}</title></head>
<body style="margin:0;padding:0;background:#07090f">
<table role="presentation" width="100%" cellspacing="0" cellpadding="0" style="background:#07090f;background-image:radial-gradient(80% 60% at 0% 0%,#14244a 0%,rgba(7,9,15,0) 60%),radial-gradient(70% 60% at 100% 100%,#0f2a22 0%,rgba(7,9,15,0) 60%)">
<tr><td align="center" style="padding:36px 16px;font-family:'Inter','Segoe UI',Roboto,Helvetica,Arial,sans-serif">
<table role="presentation" width="100%" cellspacing="0" cellpadding="0" style="max-width:520px">
<tr><td style="padding:0 4px 18px">
<table role="presentation" cellspacing="0" cellpadding="0"><tr>
<td style="vertical-align:middle"><img src="cid:mark" width="40" height="40" alt="" style="display:block;border:0"></td>
<td style="vertical-align:middle;padding-left:10px;font-family:'Bricolage Grotesque','Segoe UI',Helvetica,Arial,sans-serif;font-size:24px;font-weight:800;letter-spacing:-0.5px;color:#f4f6fb">{first}<span style="color:#6cc46b">{second}</span></td>
</tr></table>
</td></tr>
<tr><td style="background:#121620;border:1px solid #262b38;border-radius:20px;padding:30px 28px">
{top}{button}{foot}
</td></tr>
<tr><td style="padding:18px 4px 0;font-size:12px;line-height:1.5;color:#5f6678">{name} · made by {org}</td></tr>
</table>
</td></tr></table>
</body></html>"#,
            title = escape(&self.heading),
            name = crate::brand::NAME,
            org = crate::brand::ORGANISATION,
        )
    }
}

impl std::fmt::Debug for Mail {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Mail")
            .field("from", &self.from.to_string())
            .finish_non_exhaustive()
    }
}

impl Mail {
    /// The relay from the environment, or None. A relay named but unreadable
    /// is an error at startup rather than a sign-up that silently skips email.
    pub fn from_env() -> anyhow::Result<Option<Self>> {
        let url = std::env::var("SMTP_URL").unwrap_or_default();
        let from = std::env::var("MAIL_FROM").unwrap_or_default();
        if url.trim().is_empty() || from.trim().is_empty() {
            return Ok(None);
        }
        let transport = AsyncSmtpTransport::<Tokio1Executor>::from_url(url.trim())
            .map_err(|_| anyhow::anyhow!("SMTP_URL is not an smtp:// or smtps:// address"))?
            .build();
        let from: Mailbox = from
            .trim()
            .parse()
            .map_err(|_| anyhow::anyhow!("MAIL_FROM is not an address"))?;
        Ok(Some(Self {
            transport: Transport::Smtp(transport),
            from,
        }))
    }

    /// A relay that sends nothing and keeps every email, so a test can run
    /// the server as it runs with mail and open the links itself.
    pub fn outbox() -> (Self, Outbox) {
        let outbox = Outbox::default();
        let mail = Self {
            transport: Transport::Outbox(outbox.clone()),
            from: "noreply@example.com".parse().expect("a fixed address"),
        };
        (mail, outbox)
    }

    /// One email, as plain text and HTML. The relay's own words stay in the
    /// log, without its address; the caller only learns that it did not go.
    pub async fn send(&self, to: &str, subject: &str, letter: &Letter) -> AppResult<()> {
        let to_box: Mailbox = to
            .parse()
            .map_err(|_| AppError::BadRequest("That email address does not look right.".into()))?;
        // An email is read like the site: no en or em dash in it.
        let plain = |text: String| crate::text::plain_dashes(&text).into_owned();
        let subject = &plain(subject.to_string());
        let body = plain(letter.text());
        let html = plain(letter.html());
        let png = ContentType::parse("image/png").expect("a fixed type");
        let mut related = MultiPart::related()
            .singlepart(SinglePart::html(html.clone()))
            .singlepart(Attachment::new_inline("mark".to_string()).body(MARK.to_vec(), png));
        let mut inline = vec!["mark".to_string()];
        for (name, picture) in [("cover", &letter.cover), ("face", &letter.face)] {
            let Some(picture) = picture else { continue };
            // A type the server cannot name is left out rather than sent as
            // something a reader would refuse to draw.
            let Ok(kind) = ContentType::parse(&picture.mime) else {
                continue;
            };
            related = related.singlepart(
                Attachment::new_inline(name.to_string()).body(picture.bytes.clone(), kind),
            );
            inline.push(name.to_string());
        }
        let message = Message::builder()
            .from(self.from.clone())
            .to(to_box)
            .subject(subject)
            .multipart(
                MultiPart::alternative()
                    .singlepart(SinglePart::plain(body.clone()))
                    .multipart(related),
            )
            .map_err(|e| AppError::Other(anyhow::anyhow!("email not built: {e}")))?;
        let transport = match &self.transport {
            Transport::Smtp(t) => t,
            Transport::Outbox(outbox) => {
                outbox.lock().expect("outbox lock").push(Sent {
                    to: to.to_string(),
                    subject: subject.to_string(),
                    body,
                    html,
                    inline,
                });
                return Ok(());
            }
        };
        let started = std::time::Instant::now();
        let sent = transport.send(message).await;
        tracing::debug!(ms = started.elapsed().as_millis() as u64, "smtp");
        sent.map(|_| ()).map_err(|e| {
            tracing::warn!(error = %e, "email not sent");
            AppError::Unavailable("The email could not be sent. Try again in a minute.".into())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::Letter;

    fn letter() -> Letter {
        Letter {
            heading: "Confirm <your> email".into(),
            paragraphs: vec!["One click & done.".into()],
            button: Some((
                "Confirm email".into(),
                "https://example.com/verify?code=a&b".into(),
            )),
            footnote: Some("Ignore it otherwise.".into()),
            ..Default::default()
        }
    }

    #[test]
    fn the_text_part_carries_every_word_and_the_link() {
        let text = letter().text();
        assert!(text.contains("One click & done."));
        assert!(text.contains("Confirm email: https://example.com/verify?code=a&b"));
        assert!(text.ends_with("Ignore it otherwise."));
    }

    #[test]
    fn the_html_part_is_escaped_and_wears_the_wordmark() {
        let html = letter().html();
        assert!(html.contains("Confirm &lt;your&gt; email"));
        assert!(html.contains("One click &amp; done."));
        assert!(html.contains(r#"href="https://example.com/verify?code=a&amp;b""#));
        assert!(html.contains("cid:mark"));
        assert!(html.contains(r##"<span style="color:#6cc46b">"##));
        assert!(!html.contains("cid:cover"), "no cover was given");
    }

    #[test]
    fn a_cover_stands_beside_the_words_and_a_face_above_them() {
        let picture = |round| super::Picture {
            bytes: vec![1, 2, 3],
            mime: "image/jpeg".into(),
            round,
        };
        let html = Letter {
            cover: Some(picture(false)),
            face: Some(picture(true)),
            ..letter()
        }
        .html();
        let cover = html.find("cid:cover").expect("the cover is drawn");
        let face = html.find("cid:face").expect("the face is drawn");
        let heading = html.find("<h1").expect("the heading");
        assert!(cover < face && face < heading);
        assert!(html.contains("border-radius:50%"), "a person is round");
    }
}
