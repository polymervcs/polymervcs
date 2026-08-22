use std::sync::Arc;

#[cfg(feature = "server")]
pub(crate) type ServerBlobStorage = Arc::<crate::blobstorage::BlobStorage>;

#[cfg(not(feature = "server"))]
pub(crate) type ServerBlobStorage = Arc::<()>;

#[cfg(feature = "server")]
pub(crate) type ServerAuth = Arc::<crate::auth::Auth>;

#[cfg(not(feature = "server"))]
pub(crate) type ServerAuth = Arc::<()>;