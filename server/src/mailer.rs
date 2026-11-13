use anyhow::Context;
use dioxus::prelude::*;
use lettre::{AsyncSmtpTransport, AsyncTransport, Message, Tokio1Executor, message::{Mailbox, header::ContentType}, transport::smtp::authentication::Credentials};
use semver::Version;
use url::Url;

use crate::serverconfig::smtpconfig::SMTP;

const FROM_NAME: &str = "PolymerVCS";

// not currently sent; see SelfManaged::init in auth/selfmanaged/init.rs
#[allow(dead_code)]
const INIT_WELCOME_SUBJECT: &str =
"Welcome to your PolymerVCS Server!";

#[allow(dead_code)]
const INIT_WELCOME_BODY: &str =
"Welcome to your new PolymerVCS Server!

You are the first user on this server, which makes you its administrator.

Sign in with this email address and the password you chose during setup.

-PVCS";

const INVITE_SUBJECT: &str =
"You have been invited to a PolymerVCS Server";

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

    let transport = AsyncSmtpTransport::<Tokio1Executor>::relay(&config.server_url)?
        .credentials(Credentials::new(config.username.clone(), config.password.clone()))
        .build();

    info!("Mailer: SMTP");
    info!("  Server: {}", config.server_url);
    info!("  From: {}", from);

    Ok(Mailer { transport, from })
}

impl Mailer {
    #[allow(dead_code)]
    pub(crate) async fn send_init_welcome(&self, to: &str) -> Result<(), anyhow::Error> {
        self.send(to, INIT_WELCOME_SUBJECT, INIT_WELCOME_BODY).await
    }

    pub(crate) async fn send_invite(&self, to: &str, invite_url: &str, expires_in_days: i64) -> Result<(), anyhow::Error> {
        let body = format!(
"You have been invited to a PolymerVCS Server.

Open the link below to choose a password and finish setting up your account:

{invite_url}

The link can only be used once, and expires in {expires_in_days} days.

If you were not expecting this invitation you can ignore this email.

-PVCS");

        self.send(to, INVITE_SUBJECT, &body).await
    }

    pub(crate) async fn send_update_available(&self, to: &str, server_url: &Url, latest: &Version) -> Result<(), anyhow::Error> {
        let subject = format!("PolymerVCS Server {latest} is available");
        let current = env!("CARGO_PKG_VERSION");
        let body = format!(
"A new version of PolymerVCS Server is available for {server_url}

Current version: {current}
New version: {latest}

You are receiving this because you are an administrator of this server.

-PVCS");

        self.send(to, &subject, &body).await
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
