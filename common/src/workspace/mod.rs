pub mod activemerge;
pub mod workspace;

pub mod manytomany;
pub mod op;

use manytomany::pendingfile::PendingFile;
use native_db::Models;
use once_cell::sync::Lazy;
use workspace::Workspace;

pub(crate) static WORKSPACE_MODELS: Lazy<Models> = Lazy::new(|| {
    let mut models = Models::new();
    
    models.define::<Workspace>().unwrap();
    models.define::<PendingFile>().unwrap();

    models
});
