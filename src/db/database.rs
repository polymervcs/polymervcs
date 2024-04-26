use std::{cmp::min, time::SystemTime};

use crate::{
    appmessage::AppMessage,
    db::{filedata::FileData, filemetadata::FileMetadata},
    dbfs::windows::{fileattributes::FileAttributes, securitydescriptor::SecurityDescriptor},
    vcerror::VCError
}

use bytes::{Buf, Bytes, BytesMut};
use dokan::{CreateFileInfo, FileInfo, IO_SECURITY_CONTEXT};
use dokan_sys::win32::{FILE_DELETE_ON_CLOSE, FILE_MAXIMUM_DISPOSITION};
use fastcdc::v2016::StreamCDC;
use native_db::*;
use tokio::sync::broadcast::Sender;
use winapi::{shared::ntstatus::STATUS_INVALID_PARAMETER, um::winnt::ACCESS_MASK};

use super::{blob::Blob, blobsize::BlobSize, filemetadata::FileMetadataKey, workingfiledata::WorkingFileData};

fn commit_add_file(db: &Database, blob_size: &BlobSize, file_name: String, bytes: Bytes) -> Result<(), VCError> {   
    let chunker = StreamCDC::new(
        bytes.clone().reader(),
        blob_size.min,
        blob_size.average,
        blob_size.max
    );
    
    let write = db.rw_transaction()?;

    let mut blob_hashes = Vec::new();
    for chunk in chunker.filter_map(|c| c.ok()) {
        let blob_hash = blake3::hash(&chunk.data);
        write.insert(Blob {
            blob_hash: blob_hash,
            bytes: Bytes::from(chunk.data)
        })?;

        blob_hashes.push(blob_hash);
    }

    let id = db.r_transaction()?.len().primary::<FileMetadata>()?;
    write.insert(FileData {
        file_data_id: id,
        name: file_name.clone(),
        blob_hashes: blob_hashes,
    })?;
    write.insert(FileMetadata {
        file_metadata_id: id,
        name: file_name.clone(),
        file_attributes: FileAttributes::new(0_u32),
        creation_time: SystemTime::now(),
        last_access_time: SystemTime::now(),
        last_write_time: SystemTime::now(),
        file_size: 1_000_000_u64,
    })?;

    write.commit()?;
    Ok(())
}

fn create_file(
    db: &Database, 
    file_name: String, 
    security_descriptor: SecurityDescriptor, 
    desired_access: ACCESS_MASK,
    file_attributes: u32,
    share_access: u32,
    create_disposition: u32,
    create_options: u32,
) -> Result<dokan::CreateFileInfo<()>, VCError> {
    if create_disposition > FILE_MAXIMUM_DISPOSITION {
        return Err(VCError::VFSError(STATUS_INVALID_PARAMETER));
    }
    let delete_on_close = create_options & FILE_DELETE_ON_CLOSE > 0;
    //let path_info = path::split_path(&self.root, file_name)?;

    Ok(CreateFileInfo{
       context: (),
        is_dir: false,
        new_file_created: false,
    })
}

fn read_file(db: &Database, file_name: String, buffer_length: usize, offset: usize) -> Result<Bytes, VCError> {
    
    let r = db.r_transaction()?;
    let file_metadata = r.get().secondary::<FileMetadata>(FileMetadataKey::name, file_name)?.unwrap();
    let file_data = r.get().primary::<FileData>(file_metadata.file_metadata_id)?.unwrap();

    let mut running_offset = offset;
    for blob_hash in file_data.blob_hashes {
        let file_id_and_blob_hash = WorkingFileData::get_file_id_and_blob_hash(&file_metadata, &blob_hash); 

        let bytes = if let Some(current_working_file_data) = r.get().primary::<WorkingFileData>(WorkingFileData { file_id_and_blob_hash: file_id_and_blob_hash, bytes: BytesMut::new() }.native_db_primary_key())? {
            current_working_file_data.bytes.freeze()
        } else if let Some(blob) = r.get().primary::<Blob>(Blob { blob_hash: blob_hash, bytes: Bytes::new(), }.native_db_primary_key())? {
            blob.bytes
        } else {
            return Ok(Bytes::new());
        };

        if running_offset > bytes.len() {
            running_offset -= bytes.len();
            continue;
        }

        let read_length = min(buffer_length, bytes.len() - running_offset);
        let bytes = bytes.slice(running_offset..running_offset + read_length);
        return Ok(bytes);        
    }

    Ok(Bytes::new())
}

fn write_file(db: &Database, file_name: String, buffer: Bytes, offset: usize) -> Result<usize, VCError> {
    let rw = db.rw_transaction()?;
    let file_metadata = rw.get().secondary::<FileMetadata>(FileMetadataKey::name, file_name)?.unwrap();
    let file_data = rw.get().primary::<FileData>(file_metadata.file_metadata_id)?.unwrap();

    let mut running_offset = offset;
    for blob_hash in file_data.blob_hashes {
        let file_id_and_blob_hash = WorkingFileData::get_file_id_and_blob_hash(&file_metadata, &blob_hash); 
        let current_working_file_data = rw.get().primary::<WorkingFileData>(WorkingFileData { file_id_and_blob_hash: file_id_and_blob_hash, bytes: BytesMut::new() }.native_db_primary_key())?;
        
        let bytes_len = if let Some(working) = &current_working_file_data {
            working.bytes.len()
        } else if let Some(blob) = rw.get().primary::<Blob>(Blob { blob_hash: blob_hash, bytes: Bytes::new(), }.native_db_primary_key())? {
            blob.bytes.len()
        } else {
            0usize
        };
        
        if running_offset > bytes_len {
            running_offset -= bytes_len;
            continue;
        }

        let mut new_working_file_data = if let Some(current) = &current_working_file_data {
            current.clone()
        } else {
            WorkingFileData { file_id_and_blob_hash: file_id_and_blob_hash, bytes: BytesMut::with_capacity(buffer.len()) }
        };

        if running_offset + buffer.len() > new_working_file_data.bytes.len() {
            new_working_file_data.bytes.resize(running_offset + buffer.len(), 0)
        }

        new_working_file_data.bytes[running_offset..running_offset+buffer.len()].copy_from_slice(&buffer);

        if let Some(current) = current_working_file_data {
            rw.update(current, new_working_file_data)?;
        } else {
            rw.insert(new_working_file_data)?;
        }

        rw.commit()?;
        return Ok(buffer.len());
    }

    rw.commit()?;
    Ok(0usize)
}

fn delete_file(db: &Database, file_name: String) -> Result<bool, VCError> {
    let rw = db.rw_transaction()?;

    let file_metadata = if let Some(file_metadata) = rw.get().secondary::<FileMetadata>(FileMetadataKey::name, file_name).unwrap() {
        file_metadata
    }
    else {
        rw.commit()?;
        return Ok(false);   
    };

    let file_data = if let Some(file_data) = rw.get().primary::<FileData>(file_metadata.file_metadata_id).unwrap() {
        file_data
    }
    else {
        rw.commit()?;
        return Ok(false);   
    };

    // remove any working file data
    
    for blob_hash in &file_data.blob_hashes {
        let file_id_and_blob_hash = WorkingFileData::get_file_id_and_blob_hash(&file_metadata, blob_hash);    
        rw.remove(WorkingFileData { file_id_and_blob_hash: file_id_and_blob_hash, bytes: BytesMut::new()})?;
    }

    if rw.remove(file_metadata).is_err() {
        rw.commit()?;
        return Ok(false);   
    }

    if rw.remove(file_data).is_err() {
        rw.commit()?;
        return Ok(false);
    }

    rw.commit()?;
    Ok(true)
}

fn close_file(db: &Database, file_name: String) -> Result<(), VCError> {
    let rw = db.rw_transaction()?;

    if let Some(file_metadata) = rw.get().secondary::<FileMetadata>(FileMetadataKey::name, file_name).unwrap() {
        let mut file_metadata_new = file_metadata.clone();
        let now = SystemTime::now();
        file_metadata_new.last_access_time = now;
        file_metadata_new.last_access_time = now;

        rw.update( file_metadata, file_metadata_new)?;
    }
        
    rw.commit()?;
    Ok(())
}

fn get_file_info(db: &Database, file_name: String) -> Result<FileInfo, VCError> {
    let file_metadata = db.r_transaction()?.get().secondary::<FileMetadata>(FileMetadataKey::name, file_name)?.unwrap();

    Ok(FileInfo {
        attributes: file_metadata.file_attributes.get_output(false),
        creation_time: file_metadata.creation_time,
        last_access_time: file_metadata.last_access_time,
        last_write_time: file_metadata.last_write_time,
        file_size: file_metadata.file_size,
        number_of_links: 1,
        file_index: file_metadata.file_metadata_id,
    })
}

fn set_file_time(db: &Database, file_name: String) -> Result<(), VCError> {
    let rw = db.rw_transaction()?;
    
    if let Some(file_metadata) = rw.get().secondary::<FileMetadata>(FileMetadataKey::name, file_name).unwrap() {
        let mut file_metadata_new = file_metadata.clone();
        file_metadata_new.last_access_time = SystemTime::now();

        rw.update( file_metadata, file_metadata_new)?;
    };

    rw.commit()?;
    Ok(())
}

pub async fn init(tx: Sender<AppMessage>) -> Result<(), VCError> {
    let mut builder = DatabaseBuilder::new();
    builder.define::<Blob>()?;    
    builder.define::<FileMetadata>()?;
    builder.define::<BlobSize>()?;
    builder.define::<WorkingFileData>()?;
    
    let db = builder.open("./vcdb")?;        
    let blob_size: BlobSize = match db.r_transaction()?.get().primary(0u64)? {
        Some(bs) => bs,
        None => {
            let write = db.rw_transaction()?;
            let blob_size = BlobSize { id: 0, min: 128, average: 512, max: 2048 };
            write.insert(blob_size.clone())?;
            write.commit()?;
            blob_size
        },
    };

    let mut rx = tx.subscribe();
    while let Ok(msg) = rx.recv().await {
        match msg {
            AppMessage::CommitAddFile { responder, path, bytes } => {
                let res = commit_add_file(&db, &blob_size, path, bytes);
                responder.take().unwrap().send(res).unwrap();
            },
            AppMessage::Createfile { responder, path, security_descriptor, desired_access, file_attributes, share_access, create_disposition, create_options } => {
                let res = create_file(&db, path, security_descriptor, desired_access, file_attributes, share_access, create_disposition, create_options);
                responder.take().unwrap().send(Ok(res)).unwrap();
            }
            AppMessage::ReadFile { responder, path, buffer_length, offset } => {
                let res = read_file(&db, path, buffer_length, offset);
                responder.take().unwrap().send(res).unwrap();
            },
            AppMessage::WriteFile { responder, path, buffer, offset }  => {
                let res = write_file(&db, path, buffer, offset);
                responder.take().unwrap().send(res).unwrap();
            },
            AppMessage::DeleteFile { responder, path } => {
                let res = delete_file(&db, path);
                responder.take().unwrap().send(res).unwrap();
            }
            AppMessage::CloseFile { responder, path } => { 
                let res = close_file(&db, path);
                responder.take().unwrap().send(res).unwrap();
            },
            AppMessage::GetFileInfo { responder, path } => {
                let res = get_file_info(&db, path);
                responder.take().unwrap().send(res).unwrap();
            },
            AppMessage::SetFileTime { responder, path } => {
                let res = set_file_time(&db, path);
                responder.take().unwrap().send(res).unwrap();
            },
            AppMessage::Quit => break,
            _ => todo!(),
        }
    }

    Ok(())
}
