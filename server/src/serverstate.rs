use std::sync::Arc;

pub(crate) type ServerBlobStorage = Arc::<crate::blobstorage::BlobStorage>;

pub(crate) type ServerAuth = Arc::<crate::auth::Auth>;