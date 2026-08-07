use dioxus::{fullstack::extract::Extension, logger::tracing, prelude::*};

use crate::serverstate::ServerState;

#[post("/api/verify", server_state: Extension<ServerState>)]
pub(crate) async fn post_send_verification_email() -> Result<(), anyhow::Error> {
    use lettre::{AsyncSmtpTransport, AsyncTransport, Message, Tokio1Executor, message::{Mailbox, header::ContentType}, transport::smtp::authentication::Credentials,};
    
    let email = Message::builder()
        .from(Mailbox::new(None, "andrew.dot.macdonald@gmail.com".parse()?))
        .to(Mailbox::new(None, "andrew.dot.macdonald@gmail.com".parse()?))
        .subject("Testing Testing 123")
        .header(ContentType::TEXT_PLAIN)
        .body("Hello World!".to_string())?;
    
    let creds = Credentials::new("andrew.dot.macdonald@gmail.com".to_owned(), "DEADBEEFDEADBEEF".to_owned());

    let mailer = AsyncSmtpTransport::<Tokio1Executor>::relay("smtp.gmail.com")?
        .credentials(creds)
        .build();

    match mailer.send(email).await {
        Ok(_) => tracing::info!("Email sent successfully!"),
        Err(e) => tracing::error!("Could not send email: {e:?}"),
    }

    Ok(())
}