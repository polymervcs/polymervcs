
use chrono::{DateTime, Utc};
use tokio::{spawn, sync::mpsc::{self, Receiver, Sender}, task::spawn_blocking};

use crate::pvcserror::PVCSError;

use super::{branch::Branch, commit::Commit, committedfile::CommittedFile, lock::Lock, manytomany::ancestries::Ancestries, metadata::{self, Metadata, MetadataId}, onetomany::{branchparents::BranchParents, branchcommits::BranchCommits, repositorybranches::RepositoryBranches, repositorylocks::RepositoryLocks}, repository::Repository, user::User, wrapper::DatabaseWrapper};

pub fn init_database_watchers(db: DatabaseWrapper) -> Result<(), PVCSError> {
    let (tx, rx) = mpsc::channel::<DateTime<Utc>>(16);
    spawn(update_time(db.clone(), rx));  

    //Many to many
    init_database_watcher::<Ancestries>(db.clone(), tx.clone())?;

    //One to Many
    init_database_watcher::<BranchParents>(db.clone(), tx.clone())?;
    init_database_watcher::<BranchCommits>(db.clone(), tx.clone())?;
    init_database_watcher::<RepositoryBranches>(db.clone(), tx.clone())?;
    init_database_watcher::<RepositoryLocks>(db.clone(), tx.clone())?;

    //Basic
    init_database_watcher::<Branch>(db.clone(), tx.clone())?;
    init_database_watcher::<Commit>(db.clone(), tx.clone())?;
    init_database_watcher::<CommittedFile>(db.clone(), tx.clone())?;
    init_database_watcher::<Lock>(db.clone(), tx.clone())?;
    init_database_watcher::<Repository>(db.clone(), tx.clone())?;
    init_database_watcher::<User>(db.clone(), tx.clone())?;

    Ok(())
}

async fn update_time(db: DatabaseWrapper, mut rx: Receiver<DateTime<Utc>>) -> Result<(), PVCSError> {
    while let Some(update_time) = rx.recv().await {            
        let metadata = db.0.r_transaction()?.get().primary::<Metadata>(MetadataId::default())?.unwrap();
        if update_time > metadata.last_updated_time {
            let rw = db.0.rw_transaction()?;
            let mut new_metadata = metadata.clone();
            new_metadata.last_updated_time = update_time;
            rw.update(metadata, new_metadata)?;
            rw.commit()?
        }
    }

    Ok(())
}

fn init_database_watcher<T>(db: DatabaseWrapper, tx: Sender<DateTime<Utc>>) -> Result<(), PVCSError> where T: native_db::ToInput {
    let (rx, _) = db.0.watch().scan().primary().all::<T>()?;
    spawn_blocking(move || {
        while let Some(_res) = rx.recv().ok() {
            tx.try_send(Utc::now()).unwrap();
        }
    });

    Ok(())
}
