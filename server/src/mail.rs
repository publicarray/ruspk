//! Mail with links to the web UI.

use anyhow::{Context, Result};
use lazy_static::lazy_static;
use lettre::message::Mailbox;
use lettre::message::header::ContentType;
use lettre::transport::smtp::authentication::Credentials;
use lettre::{Message, SmtpTransport, Transport};
use std::time::Duration;

fn var(name: &str) -> String {
    std::env::var(name).unwrap_or_default().trim().to_string()
}

lazy_static! {
    static ref SMTP_SERVER: String = var("SMTP_SERVER");
    static ref SMTP_PORT: String = var("SMTP_PORT");
    static ref SMTP_TLS: String = var("SMTP_TLS");
    static ref SMTP_USERNAME: String = var("SMTP_USERNAME");
    static ref SMTP_PASSWORD: String = var("SMTP_PASSWORD");
    static ref SMTP_FROM: String = var("SMTP_FROM");
    /// Where people reach the web UI. Never taken from the request, whose Host
    /// header would let others choose where the links in a mail lead.
    static ref PUBLIC_URL: String = var("PUBLIC_URL").trim_end_matches('/').to_string();
}

pub fn is_configured() -> bool {
    !SMTP_SERVER.is_empty() && !SMTP_FROM.is_empty() && !PUBLIC_URL.is_empty()
}

pub fn link(page: &str) -> String {
    format!("{}/{page}", *PUBLIC_URL)
}

/// Send in the background, so that the response does not show whether there was
/// anything to send.
pub fn send(to: String, subject: &'static str, body: String) {
    actix_web::rt::task::spawn_blocking(move || match deliver(&to, subject, body) {
        Ok(()) => debug!("Sent mail: {subject}"),
        Err(e) => error!("Could not send mail \"{subject}\": {e:#}"),
    });
}

fn deliver(to: &str, subject: &str, body: String) -> Result<()> {
    let message = Message::builder()
        .from(SMTP_FROM.parse::<Mailbox>().context("SMTP_FROM")?)
        .to(Mailbox::new(None, to.parse().context("recipient")?))
        .subject(subject)
        .header(ContentType::TEXT_PLAIN)
        .body(body)?;
    transport()?.send(&message)?;
    Ok(())
}

fn transport() -> Result<SmtpTransport> {
    let port = match SMTP_PORT.as_str() {
        "" => None,
        port => Some(port.parse::<u16>().context("SMTP_PORT")?),
    };
    let tls = match (SMTP_TLS.as_str(), port) {
        ("", None | Some(465)) => "tls",
        ("", _) => "starttls",
        (tls, _) => tls,
    };
    let mut builder = match tls {
        "tls" => SmtpTransport::relay(&SMTP_SERVER)?,
        "starttls" => SmtpTransport::starttls_relay(&SMTP_SERVER)?,
        "none" => SmtpTransport::builder_dangerous(SMTP_SERVER.as_str()),
        other => anyhow::bail!("SMTP_TLS is \"{other}\" instead of tls, starttls or none"),
    };
    if let Some(port) = port {
        builder = builder.port(port);
    }
    if !SMTP_USERNAME.is_empty() {
        builder = builder.credentials(Credentials::new(SMTP_USERNAME.clone(), SMTP_PASSWORD.clone()));
    }
    Ok(builder.timeout(Some(Duration::from_secs(20))).build())
}
