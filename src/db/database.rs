use std::time::SystemTime;

use crate::{appmessage::AppMessage, db::filemetadata::FileMetadata, db::filedata::FileData, dbfs::windows::fileattributes::FileAttributes};

use bytes::{Bytes, Buf};
use dokan::FileInfo;
use fastcdc::v2016::StreamCDC;
use native_db::*;
use tokio::sync::broadcast::Sender;

use super::{blob::Blob, blobhash::BlobHash, blobsize::BlobSize, filemetadata::FileMetadataKey};

fn add_file(db: &Database, blob_size: &BlobSize, file_name: String, bytes: Bytes) -> Result<(), db_type::Error> {
    let chunker = StreamCDC::new(
        bytes.clone().reader(),
        blob_size.min,
        blob_size.average,
        blob_size.max
    );
    
    let write = db.rw_transaction()?;

    let mut blob_hashes = Vec::new();
    for chunk in chunker.filter_map(|c| c.ok()) {

        let start = chunk.offset as usize;
        let end = (start + chunk.length) as usize;

        let data = &bytes[start..end];

        let id = db.r_transaction()?.len().primary::<Blob>()?;
        
        write.insert(Blob {
            id: id,
            blob_hash: BlobHash {
                hash: chunk.hash,
                data_size: u16::try_from(data.len()).unwrap()
            },
            bytes: data.to_vec()
        })?;

        blob_hashes.push(id);
    }

    let id = db.r_transaction()?.len().primary::<FileMetadata>()?;
    write.insert(FileData {
        id: id,
        name: file_name.clone(),
        blob_hashes: blob_hashes,
    })?;
    write.insert(FileMetadata {
        id: id,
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

fn get_file_info(db: &Database, file_name: String) -> Result<FileInfo, db_type::Error> {
    let file_metadata = db.r_transaction()?.get().secondary::<FileMetadata>(FileMetadataKey::name, file_name)?.unwrap();

    Ok(FileInfo {
        attributes: file_metadata.file_attributes.get_output(false),
        creation_time: file_metadata.creation_time,
        last_access_time: file_metadata.last_access_time,
        last_write_time: file_metadata.last_write_time,
        file_size: file_metadata.file_size,
        number_of_links: 1,
        file_index: file_metadata.id,
    })
}

fn set_file_time(db: &Database, file_name: String) -> Result<(), db_type::Error> {
    let rw = db.rw_transaction()?;
    let file_metadata = rw.get().secondary::<FileMetadata>(FileMetadataKey::name, file_name)?.unwrap();
    let mut file_metadata_new = file_metadata.clone();
    file_metadata_new.last_access_time = SystemTime::now();

    rw.update( file_metadata, file_metadata_new)?;
    rw.commit()?;

    Ok(())
}

pub async fn init(tx: Sender<AppMessage>) -> Result<(), db_type::Error> {
    let mut builder = DatabaseBuilder::new();
    builder.define::<Blob>()?;    
    builder.define::<FileMetadata>()?;
    builder.define::<BlobSize>()?;
    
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
            AppMessage::AddFile { responder, path, bytes } => {
                let res = add_file(&db, &blob_size, path, bytes);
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
