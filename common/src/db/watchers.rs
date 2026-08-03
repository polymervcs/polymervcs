use std::sync::Arc;

use native_db::Database;
use tokio::{spawn, sync::mpsc::{self, Receiver, Sender}, task::spawn_blocking};

use crate::pvcserror::PVCSError;

use super::{branch::Branch, commit::Commit, committedfile::CommittedFile, datetime::DateTime, lock::Lock, manytomany::ancestry::Ancestry, onetomany::{branchcommits::BranchCommits, branchparents::BranchParents}, repository::{Repository, RepositoryId}, user::User};

pub fn init_database_watchers(db: Arc<Database<'static>>) -> Result<(), PVCSError> {
    let (tx, rx) = mpsc::channel::<DateTime>(16);
    spawn(update_time(db.clone(), rx));  

    //Many to many
    init_database_watcher::<Ancestry>(db.clone(), tx.clone())?;

    //One to Many
    init_database_watcher::<BranchParents>(db.clone(), tx.clone())?;
    init_database_watcher::<BranchCommits>(db.clone(), tx.clone())?;

    //Basic
    init_database_watcher::<Branch>(db.clone(), tx.clone())?;
    init_database_watcher::<Commit>(db.clone(), tx.clone())?;
    init_database_watcher::<CommittedFile>(db.clone(), tx.clone())?;
    init_database_watcher::<Lock>(db.clone(), tx.clone())?;
    init_database_watcher::<User>(db.clone(), tx.clone())?;

    Ok(())
}

async fn update_time<'a>(db: Arc<Database<'a>>, mut rx: Receiver<DateTime>) -> Result<(), PVCSError> {
    while let Some(update_time) = rx.recv().await {            
        let repository = db.r_transaction()?.get().primary::<Repository>(RepositoryId::default())?.unwrap();
        if update_time.0 > repository.last_updated_time.0 {
            let rw = db.rw_transaction()?;
            let mut new_metadata = repository.clone();
            new_metadata.last_updated_time = update_time;
            rw.update(repository, new_metadata)?;
            rw.commit()?
        }
    }

    Ok(())
}

fn init_database_watcher<'a, T>(db: Arc<Database<'a>>, tx: Sender<DateTime>) -> Result<(), PVCSError> where T: native_db::ToInput {
    let (rx, _) = db.watch().scan().primary().all::<T>()?;
    spawn_blocking(move || {
        while let Some(_res) = rx.recv().ok() {
            tx.try_send(DateTime(jiff::Timestamp::now())).unwrap();
        }
    });

    Ok(())
}
