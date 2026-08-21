use std::sync::Arc;
#[cfg(feature = "server")]
use std::path::PathBuf;

#[cfg(feature = "server")]
use crate::{blobstorage::BlobStorage, auth::Auth, pullupdates::PullUpdatesServer};

#[allow(dead_code)]
pub(crate) type ServerState = Arc::<ServerStateInner>;

// current_dir, db, and blob_storage are only read by the api/protected routes
// that are still disabled in api/protected/mod.rs
#[allow(dead_code)]
#[cfg(feature = "server")]
pub struct ServerStateInner {
    pub current_dir: PathBuf,
    pub db: toasty::Db,
    pub blob_storage: BlobStorage,
    pub auth: Auth,
    pub pull_updates: PullUpdatesServer,
}

#[allow(dead_code)]
#[cfg(not(feature = "server"))]
pub(crate) struct ServerStateInner { }