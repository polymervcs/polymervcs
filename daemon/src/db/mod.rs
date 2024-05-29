pub mod databaserequestmessage;

pub mod op;

use std::fs;

use chrono::Utc;
use common::{db::{blob::Blob, blobsize::BlobSize, branch::{Branch, BranchId}, commit::Commit, committedwinfile::CommittedWinFile, manytomany::{ancestries::Ancestries, workingancestries::WorkingAncestries}, onetomany::{branchcommits::BranchCommits, repositorybranches::{RepositoryBranches, RepositoryBranchesId}}, repository::{Repository, RepositoryId}, workingwinfile::WorkingWinFile, workspace::{Workspace, WorkspaceId}, *}, vcerror::VCError};
use native_db::{Database, DatabaseBuilder};
use tokio::sync::broadcast::Sender;

use common::db::op::commit::commit;
use crate::{appmessage::AppMessage, dbfs::{filesystemmessage::FilesystemMessage, windows::{clean_up, close_file, create_file, delete_directory, delete_file, find_files, get_file_info, get_file_security, move_file, read_file, set_allocation_size, set_end_of_file, set_file_attributes, set_file_security, set_file_time, write_file}}};

use self::{databaserequestmessage::DatabaseRequestMessage, op::getworkspacename::get_workspace_name};

pub async fn init(tx: Sender<AppMessage>) -> Result<(), VCError> {
    let mut builder = DatabaseBuilder::new();
    builder.set_cache_size(256 * 1024 * 1024);
    
    builder.define::<Ancestries>()?;
    builder.define::<WorkingAncestries>()?;

    builder.define::<BranchCommits>()?;
    builder.define::<RepositoryBranches>()?;

    builder.define::<Blob>()?;
    builder.define::<Branch>()?;
    builder.define::<Commit>()?;
    builder.define::<CommittedWinFile>()?;
    builder.define::<Repository>()?;
    builder.define::<WorkingWinFile>()?;
    builder.define::<Workspace>()?;
    
    let db_path = "./vcdb";

    let _ = fs::remove_file(&db_path);

    let db = match builder.open(&db_path) {
        Ok(db) => db,
        Err(_) => match builder.create(&db_path) {
            Ok(db) => db,
            Err(err) => return Err(VCError::DatabaseError(err)),
        }
    };   
    
    // TODO: Don't automatically create any defaults, use cmd/gui/web/whatever tools
    create_defaults(&db)?;

    let mut rx = tx.subscribe();
    while let Ok(msg) = rx.recv().await {
        match msg {
            AppMessage::Commit { responder } => {
                let res = commit(&db);
                responder.take().unwrap().send(res).unwrap();
            },
            AppMessage::DatabaseRequest(msg) => match msg {
                DatabaseRequestMessage::GetWorkspaceName { responder } => {
                    let res = get_workspace_name(&db);
                    responder.take().unwrap().send(res).unwrap();
                },
            },
            AppMessage::Filesystem(msg) => match msg {
                FilesystemMessage::Createfile { responder, path, security_descriptor, desired_access, file_attributes, share_access, create_disposition, create_options, requester_token } => {
                    let res = create_file(&db, path, security_descriptor, desired_access, file_attributes, share_access, create_disposition, create_options, requester_token);
                    responder.take().unwrap().send(res).unwrap();
                },
                FilesystemMessage::Cleanup { responder, path, delete } => {
                    let res = clean_up(&db, path, delete);
                    responder.take().unwrap().send(res).unwrap();
                },
                FilesystemMessage::ReadFile { responder, path, read_file_bufffer, offset } => {
                    let res = read_file(&db, path, read_file_bufffer, offset);
                    responder.take().unwrap().send(res).unwrap();
                },
                FilesystemMessage::WriteFile { responder, path, buffer, offset }  => {
                    let res = write_file(&db, path, buffer, offset);
                    responder.take().unwrap().send(res).unwrap();
                },
                FilesystemMessage::SetEndOfFile { responder, path, offset } => {
                    let res = set_end_of_file(&db, path, offset);
                    responder.take().unwrap().send(res).unwrap();
                },
                FilesystemMessage::SetAllocationSize { responder, path, size } => {
                    let res = set_allocation_size(&db, path, size);
                    responder.take().unwrap().send(res).unwrap();
                },
                FilesystemMessage::DeleteFile { responder, path } => {
                    let res = delete_file(&db, path);
                    responder.take().unwrap().send(res).unwrap();
                },
                FilesystemMessage::DeleteDirectory { responder, path } => {
                    let res = delete_directory(&db, path);
                    responder.take().unwrap().send(res).unwrap();
                },
                FilesystemMessage::MoveFile { responder, file_name, new_file_name, replace_if_existing } => {
                    let res: Result<(), VCError> = move_file(&db, file_name, new_file_name, replace_if_existing);
                    responder.take().unwrap().send(res).unwrap();
                },
                FilesystemMessage::CloseFile { responder, path } => { 
                    let res = close_file(&db, path);
                    responder.take().unwrap().send(res).unwrap();
                },
                FilesystemMessage::GetFileInfo { responder, path } => {
                    let res = get_file_info(&db, path);
                    responder.take().unwrap().send(res).unwrap();
                },
                FilesystemMessage::SetFileAttributes { responder, path, file_attributes } => {
                    let res = set_file_attributes(&db, path, file_attributes);
                    responder.take().unwrap().send(res).unwrap();
                },
                FilesystemMessage::SetFileTime { responder, path } => {
                    let res = set_file_time(&db, path);
                    responder.take().unwrap().send(res).unwrap();
                },
                FilesystemMessage::FindFiles { responder, path } => {
                    let res = find_files(&db, path);
                    responder.take().unwrap().send(res).unwrap();
                },
                FilesystemMessage::GetFileSecurity { responder, path } => {
                    let res = get_file_security(&db, path);
                    responder.take().unwrap().send(res).unwrap();
                },
                FilesystemMessage::SetFileSecurity { responder, path, security_information, security_descriptor } => {
                    let res = set_file_security(&db, path, security_information, security_descriptor);
                    responder.take().unwrap().send(res).unwrap();
                },
            }
            AppMessage::Quit => break,
            _ => continue,
        }
    }

    Ok(())
}


fn create_defaults(db: &Database) -> Result<(), VCError> {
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
        let root_win_file_id = reset_workspace(&rw, now)?;
        
        rw.insert(Workspace {
            workspace_id: WorkspaceId::default(),
            name: "Workspace".to_owned(),
            repository_id: RepositoryId::default(),
            root_win_file_id,
            working_branch_id: Some(BranchId::default()),
            working_commit_id: None,
        })?;
        rw.commit()?;
    };

    Ok(())
}