pub mod blob;
pub mod blobsize;
pub mod branch;
pub mod commit;
pub mod committedfile;
pub mod datetime;
pub mod diff;
pub mod file;
pub mod lock;
pub mod path;
pub mod repository;
pub mod user;
pub mod watchers;

pub mod manytomany;
pub mod onetomany;
pub mod op;

use branch::Branch;
use lock::Lock;
use once_cell::sync::Lazy;
use committedfile::CommittedFile;
use native_db::Models;
use onetomany::{branchparents::BranchParents, branchcommits::BranchCommits};
use repository::Repository;
use user::User;

use crate::db::path::Path;

use self::{commit::Commit, manytomany::ancestry::Ancestry};

pub(crate) static MODELS: Lazy<Models> = Lazy::new(|| {
    let mut models = Models::new();

    //Many to Many
    models.define::<Ancestry>().unwrap();

    //One to Many
    models.define::<BranchParents>().unwrap();
    models.define::<BranchCommits>().unwrap();

    //Basic
    models.define::<Branch>().unwrap();
    models.define::<Commit>().unwrap();
    models.define::<CommittedFile>().unwrap();
    models.define::<Lock>().unwrap();
    models.define::<Path>().unwrap();
    models.define::<Repository>().unwrap();
    models.define::<User>().unwrap();

    models
});
