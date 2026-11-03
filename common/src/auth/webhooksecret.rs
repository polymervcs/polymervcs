pub const WEBHOOK_SECRET_ID: i64 = 1;

#[derive(toasty::Model)]
pub struct WebhookSecret {
    #[key]
    pub id: i64,
    pub secret: String,
}
