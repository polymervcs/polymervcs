use chrono::Utc;
use native_db::Database;

use crate::{db::{blobsize::BlobSize, branch::{Branch, BranchId}, onetomany::repositorybranches::{RepositoryBranches, RepositoryBranchesId}, repository::{Repository, RepositoryId}, workspace::{Workspace, WorkspaceId}}, fs::resetworkspace::reset_workspace, vcerror::VCError};

pub fn create_defaults(db: &Database) -> Result<(), VCError> {
    let now = Utc::now();

    if let None = db.r_transaction()?.get().primary::<Repository>(RepositoryId::default().0)? {
        let rw = db.rw_transaction()?;
        rw.insert(Repository {
            repository_id: RepositoryId::default(),
            name: "Repository".to_owned(),
            creation_time: now,
            blob_size: BlobSize { min: 128, average: 512, max: 2048 },
        })?;
        rw.commit()?;
    };

    if let None = db.r_transaction()?.get().primary::<Branch>(BranchId::default().0)? {
        let rw = db.rw_transaction()?;
        rw.insert(Branch {
            branch_id: BranchId::default(),
            parent_commit_id: None,
            name: "Main".to_owned(),
            creation_time: now,
        })?;
        rw.commit()?;
    }

    if let None = db.r_transaction()?.get().primary::<RepositoryBranches>(RepositoryBranchesId::default().0)? {
        let rw = db.rw_transaction()?;
        rw.insert(RepositoryBranches {
            repository_branches_id: RepositoryBranchesId::default(),
            repository_id: RepositoryId::default(),
            branch_id: BranchId::default(),
        })?;
        rw.commit()?;
    }

    if let None = db.r_transaction()?.get().primary::<Workspace>(WorkspaceId::default().0)? {        
        
        let now = Utc::now();

        let rw = db.rw_transaction()?;
        let root_win_file_id = reset_workspace(&db)?;
        
        rw.insert(Workspace {
            workspace_id: WorkspaceId::default(),
            name: "Workspace".to_owned(),
            repository_id: RepositoryId::default(),
            working_branch_id: Some(BranchId::default()),
            working_commit_id: None,
        })?;
        rw.commit()?;
    };

    Ok(())
}