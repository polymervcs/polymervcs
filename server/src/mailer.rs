use anyhow::Context;
use dioxus::prelude::*;
use lettre::{AsyncSmtpTransport, AsyncTransport, Message, Tokio1Executor, message::{Mailbox, header::ContentType}, transport::smtp::authentication::Credentials};

use crate::serverconfig::smtpconfig::SMTP;

const FROM_NAME: &str = "PolymerVCS";

const INIT_WELCOME_SUBJECT: &str =
"Welcome to your PolymerVCS Server!";

const INIT_WELCOME_BODY: &str =
"Welcome to your new PolymerVCS Server!

You are the first user on this server, which makes you its administrator.

Sign in with this email address and the password you chose during setup.

-PVCS";

#[derive(Debug)]
pub(crate) struct Mailer {
    transport: AsyncSmtpTransport<Tokio1Executor>,
    from: Mailbox,
}

pub(crate) fn build_mailer(config: &SMTP) -> Result<Mailer, anyhow::Error> {
    let from = Mailbox::new(
        Some(FROM_NAME.to_string()),
        config.username.parse().with_context(|| format!("SMTP Username '{}' must be an email address, it is used as the From address", config.username))?,
    );

    // Only smtp:// (plain, or ?tls=required for STARTTLS) and smtps:// (implicit TLS) are understood.
    let transport = AsyncSmtpTransport::<Tokio1Executor>::from_url(config.server_url.as_str())
        .with_context(|| format!("SMTP Server URL '{}' must be an smtp:// or smtps:// URL", config.server_url))?
        .credentials(Credentials::new(config.username.clone(), config.password.clone()))
        .build();

    info!("Mailer: SMTP");
    info!("  Server: {}", config.server_url);
    info!("  From: {}", from);

    Ok(Mailer { transport, from })
}

impl Mailer {
    pub(crate) async fn send_init_welcome(&self, to: &str) -> Result<(), anyhow::Error> {
        self.send(to, INIT_WELCOME_SUBJECT, INIT_WELCOME_BODY).await
    }

    async fn send(&self, to: &str, subject: &str, body: &str) -> Result<(), anyhow::Error> {
        let email = Message::builder()
            .from(self.from.clone())
            .to(Mailbox::new(None, to.parse()?))
            .subject(subject)
            .header(ContentType::TEXT_PLAIN)
            .body(body.to_string())?;

        self.transport.send(email).await?;

        Ok(())
    }
}
