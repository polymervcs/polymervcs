use std::{path::PathBuf, sync::Arc};

#[cfg(feature = "server")]
use crate::{blobstorage::BlobStorage, login::Login};

pub(crate) type ServerState = Arc::<ServerStateInner>;

#[cfg(feature = "server")]
pub struct ServerStateInner {
    pub current_dir: PathBuf,
    //pub db: toasty::Db,
    pub blob_storage: BlobStorage,
    pub login: Login
}

#[cfg(not(feature = "server"))]
struct ServerStateInner { }