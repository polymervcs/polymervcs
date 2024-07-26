pub mod activemerge;
pub mod createdefaults;
pub mod workspace;

pub mod manytomany;
pub mod op;

use crate::workspace::manytomany::workingancestries::WorkingAncestries;
use native_db::Models;
use once_cell::sync::Lazy;
use workspace::Workspace;

pub static WORKSPACE_MODELS: Lazy<Models> = Lazy::new(|| {
    let mut models = Models::new();
    models.define::<WorkingAncestries>().unwrap();
    
    models.define::<Workspace>().unwrap();

    models
});
