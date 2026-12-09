//! Sending email: only the link that confirms an address, for now.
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

use lettre::message::{header::ContentType, Mailbox};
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
    pub body: String,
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

    /// One plain-text email. The relay's own words stay in the log, without
    /// its address; the caller only learns that it did not go.
    pub async fn send(&self, to: &str, subject: &str, body: String) -> AppResult<()> {
        let to_box: Mailbox = to
            .parse()
            .map_err(|_| AppError::BadRequest("That email address does not look right.".into()))?;
        let message = Message::builder()
            .from(self.from.clone())
            .to(to_box)
            .subject(subject)
            .header(ContentType::TEXT_PLAIN)
            .body(body.clone())
            .map_err(|e| AppError::Other(anyhow::anyhow!("email not built: {e}")))?;
        let transport = match &self.transport {
            Transport::Smtp(t) => t,
            Transport::Outbox(outbox) => {
                outbox.lock().expect("outbox lock").push(Sent {
                    to: to.to_string(),
                    subject: subject.to_string(),
                    body,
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
