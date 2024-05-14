use crate::{
    appmessage::AppMessage, db::{vc::{blob::Blob, blobsize::BlobSize, branch::Branch, changeset::Changeset, commit::Commit, committedwinfile::CommittedWinFile, iswinfile::IsWinFile, op::commit::commit, workingwinfile::{WorkingWinFile, WorkingWinFileKey}, workspace::{self, Workspace, WorkspaceId}}, windows::*}, main, vcerror::VCError
};

use chrono::{TimeZone, Utc};
use native_db::{transaction::RwTransaction, *};
use tokio::sync::broadcast::Sender;

pub async fn init(tx: Sender<AppMessage>) -> Result<(), VCError> {
    let mut builder = DatabaseBuilder::new();
    builder.set_cache_size(256 * 1024 * 1024);
    
    builder.define::<Blob>()?;    
    builder.define::<BlobSize>()?;
    builder.define::<Branch>()?;
    builder.define::<Changeset>()?;
    builder.define::<Commit>()?;
    builder.define::<CommittedWinFile>()?;
    builder.define::<WorkingWinFile>()?;
    builder.define::<Workspace>()?;
    
    let db_path = "./vcdb";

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
                let blob_size = db.r_transaction()?.get().primary::<BlobSize>(BlobSize::key())?.unwrap();
                let res = commit(&db, blob_size);
                responder.take().unwrap().send(res).unwrap();
            },
            AppMessage::Createfile { responder, path, security_descriptor, desired_access, file_attributes, share_access, create_disposition, create_options, requester_token } => {
                let res = create_file(&db, path, security_descriptor, desired_access, file_attributes, share_access, create_disposition, create_options, requester_token);
                responder.take().unwrap().send(res).unwrap();
            },
            AppMessage::Cleanup { responder, path, delete } => {
                let res = clean_up(&db, path, delete);
                responder.take().unwrap().send(res).unwrap();
            },
            AppMessage::ReadFile { responder, path, read_file_bufffer, offset } => {
                let res = read_file(&db, path, read_file_bufffer, offset);
                responder.take().unwrap().send(res).unwrap();
            },
            AppMessage::WriteFile { responder, path, buffer, offset }  => {
                let res = write_file(&db, path, buffer, offset);
                responder.take().unwrap().send(res).unwrap();
            },
            AppMessage::SetEndOfFile { responder, path, offset } => {
                let res = set_end_of_file(&db, path, offset);
                responder.take().unwrap().send(res).unwrap();
            },
            AppMessage::SetAllocationSize { responder, path, size } => {
                let res = set_allocation_size(&db, path, size);
                responder.take().unwrap().send(res).unwrap();
            },
            AppMessage::DeleteFile { responder, path } => {
                let res = delete_file(&db, path);
                responder.take().unwrap().send(res).unwrap();
            },
            AppMessage::DeleteDirectory { responder, path } => {
                let res = delete_directory(&db, path);
                responder.take().unwrap().send(res).unwrap();
            },
            AppMessage::MoveFile { responder, file_name, new_file_name, replace_if_existing } => {
                let res: Result<(), VCError> = move_file(&db, file_name, new_file_name, replace_if_existing);
                responder.take().unwrap().send(res).unwrap();
            },
            AppMessage::CloseFile { responder, path } => { 
                let res = close_file(&db, path);
                responder.take().unwrap().send(res).unwrap();
            },
            AppMessage::GetFileInfo { responder, path } => {
                let res = get_file_info(&db, path);
                responder.take().unwrap().send(res).unwrap();
            },
            AppMessage::SetFileAttributes { responder, path, file_attributes } => {
                let res = set_file_attributes(&db, path, file_attributes);
                responder.take().unwrap().send(res).unwrap();
            },
            AppMessage::SetFileTime { responder, path } => {
                let res = set_file_time(&db, path);
                responder.take().unwrap().send(res).unwrap();
            },
            AppMessage::FindFiles { responder, path } => {
                let res = find_files(&db, path);
                responder.take().unwrap().send(res).unwrap();
            },
            AppMessage::GetFileSecurity { responder, path } => {
                let res = get_file_security(&db, path);
                responder.take().unwrap().send(res).unwrap();
            },
            AppMessage::SetFileSecurity { responder, path, security_information, security_descriptor } => {
                let res = set_file_security(&db, path, security_information, security_descriptor);
                responder.take().unwrap().send(res).unwrap();
            }
            AppMessage::Quit => break,
            _ => continue,
        }
    }

    Ok(())
}


fn create_defaults(db: &Database) -> Result<(), VCError> {
    let r = db.r_transaction()?;
    let now = Utc::now();

    if let None = r.get().primary::<BlobSize>(BlobSize::key())? {
        let rw: RwTransaction = db.rw_transaction()?;
        rw.insert(BlobSize { min: 128, average: 512, max: 2048 })?;
        rw.commit()?;
    };

    if let None = r.get().primary::<Workspace>(0u128)? {
        let main_branch = Branch::new(now, None, "Main".to_owned());

        let working = WorkingWinFile::new_root(now);
        
        let workspace = Workspace {
            workspace_id: WorkspaceId::new(Utc.timestamp_opt(0, 0).unwrap()),
            name: "Workspace 0".to_owned(),
            win_file_root_id: working.win_file().win_file_id,
            active_branch_id: Some(main_branch.branch_id.clone()),
            previous_changeset_id: None,
        };
        
        let rw = db.rw_transaction()?;
        rw.insert(working)?;
        rw.insert(main_branch)?;
        rw.insert(workspace.clone())?;
        rw.commit()?;
    };

    Ok(())
}