use std::sync::Arc;

pub(crate) type ServerBlobStorage = Arc::<crate::blobstorage::BlobStorage>;

pub(crate) type ServerAuth = Arc::<crate::auth::Auth>;

pub(crate) type ServerWebhookSender = Option<Arc<crate::webhooks::webhooksender::WebhookSender>>;
