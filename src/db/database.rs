use crate::{
    appmessage::AppMessage,
    vcerror::VCError
};

use native_db::{transaction::RwTransaction, *};
use tokio::sync::broadcast::Sender;

use super::{
    blob::Blob, blobsize::BlobSize, 
    op::{cleanup::cleanup, closefile::close_file, createfile::create_file, deletedirectory::delete_directory, deletefile::delete_file, findfiles::find_files, getfileinfo::get_file_info, getfilesecurity::get_file_security, movefile::move_file, readfile::read_file, setallocationsize::set_allocation_size, setendoffile::set_end_of_file, setfileattributes::set_file_attributes, setfilesecurity::set_file_security, setfiletime::set_file_time, writefile::write_file},
    working::*
};

pub async fn init(tx: Sender<AppMessage>) -> Result<(), VCError> {
    let mut builder = DatabaseBuilder::new();
    builder.define::<Blob>()?;    
    builder.define::<BlobSize>()?;
    //builder.define::<CommitedWinFile>()?;
    builder.define::<WorkingWinFile>()?;
    
    let db_path = "./vcdb";

    let db = match builder.open(&db_path) {
        Ok(db) => db,
        Err(_) => match builder.create(&db_path) {
            Ok(db) => db,
            Err(err) => return Err(VCError::DatabaseError(err)),
        }
    };   
         
    if let None = db.r_transaction()?.get().primary::<BlobSize>(0u64)? {
        let rw: RwTransaction = db.rw_transaction()?;
        rw.insert(BlobSize { id: 0, min: 128, average: 512, max: 2048 })?;
        rw.commit()?;
    };

    if let None = db.r_transaction()?.get().primary::<WorkingWinFile>(WorkingWinFile::root_win_file_id().as_u128())? {
        let rw = db.rw_transaction()?;
        rw.insert(WorkingWinFile::root())?;
        rw.commit()?;
    }

    let mut rx = tx.subscribe();
    while let Ok(msg) = rx.recv().await {
        match msg {
            AppMessage::Createfile { responder, path, security_descriptor, desired_access, file_attributes, share_access, create_disposition, create_options, requester_token } => {
                let res = create_file(&db, path, security_descriptor, desired_access, file_attributes, share_access, create_disposition, create_options, requester_token);
                responder.take().unwrap().send(res).unwrap();
            },
            AppMessage::Cleanup { responder, path, delete } => {
                let res = cleanup(&db, path, delete);
                responder.take().unwrap().send(res).unwrap();
            },
            AppMessage::ReadFile { responder, path, buffer_length, offset } => {
                let res = read_file(&db, path, buffer_length, offset);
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
