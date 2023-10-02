use crate::{appmessage::AppMessage, db::filemetadata::FileMetadata};

use bincode::Options;
use bytes::{Bytes, Buf};
use fastcdc::v2016::StreamCDC;
use serde::{Serialize, de::DeserializeOwned};
use sled::{Db, Tree, Transactional, transaction::ConflictableTransactionError};
use tokio::sync::broadcast::Sender;

use super::{table::Table, index::Index, result::DbResult, blobsize::BlobSize, blob::Blob, blobhash::BlobHash};

pub struct Database {
    pub db: Db,
    blob_size: BlobSize
}

impl Database {
    pub fn open() -> Self {
        let db = sled::open(".vc").unwrap();
        let config = db.open_tree("config").unwrap();

        Self {  
            db: db,
            blob_size: BlobSize {
                min: get_or_default(&config, &"blob_size_min", 128).unwrap(),
                average: get_or_default(&config, &"blob_size_average", 512).unwrap(),
                max: get_or_default(&config, &"blob_size_max", 2048).unwrap()
            },
        }
    }

    pub fn open_tree(db: &Database, name: &str) -> Result<Tree, sled::Error> {
        db.db.open_tree(&name)
    }  

    pub fn gererate_id(db: &Database) -> u64 {
        db.db.generate_id().unwrap()
    }    
}

impl Drop for Database {
    fn drop(&mut self) {
        self.db.flush().unwrap();
    }
}

fn get_or_default<K, V>(tree: &Tree, key: &K, default: V) -> DbResult<V> where K: Serialize, V: DeserializeOwned + Serialize + Send{
    let key = encode(key).unwrap();
    match tree.get(&key).unwrap() {
        Some(v) => decode::<V>(&v),
        None => {
             tree.insert(&key, encode(&default).unwrap()).unwrap();
             Ok(default)
        },
    }
}

pub fn encode<T: ?Sized + Serialize>(item: &T) -> DbResult<Vec<u8>> {
    Ok(bincode::DefaultOptions::new()
        .with_big_endian()
        .with_fixint_encoding()
        .allow_trailing_bytes()
        .serialize(&item)?)
}

pub(crate) fn decode<T: DeserializeOwned>(bytes: &[u8]) -> DbResult<T> {
    Ok(bincode::DefaultOptions::new()
        .with_big_endian()
        .with_fixint_encoding()
        .allow_trailing_bytes()
        .deserialize(bytes)?)
}

fn add_file(
    engine: &Database,
    blob_table: &Table<Blob>,
    blob_table_blob_hash_index: &Index<Blob, BlobHash>,
    file_metadata_table: &Table<FileMetadata>,
    file_metadata_name_index: &Index<FileMetadata, String>,
    blob_size: &BlobSize,
    file_name: String,
    bytes: Bytes)
    -> Result<(), ()> {
        (&blob_table.tree, &blob_table_blob_hash_index.tree, &file_metadata_table.tree, &file_metadata_name_index.tree).transaction(move |(blobs_tree, blobs_index_tree, file_metadata_tree, file_metadata_index_tree)| {

            let chunker = StreamCDC::new(
                bytes.clone().reader(),
                blob_size.min,
                blob_size.average,
                blob_size.max
            );
            
            let mut blob_hashes = Vec::new();
            for chunk in chunker.filter_map(|c| c.ok()) {

                let start = chunk.offset as usize;
                let end = (start + chunk.length) as usize;

                let data = &bytes[start..end];

                let blob = Blob{
                    blob_hash: BlobHash {
                        hash: chunk.hash,
                        data_size: u16::try_from(data.len()).unwrap()
                    },
                    bytes: data.to_vec()
                };

                let id = encode(&engine.db.generate_id().unwrap()).unwrap();

                blobs_tree.insert(id.as_slice(), encode(&blob).unwrap())?;
                blobs_index_tree.insert(encode(&blob.blob_hash).unwrap(), id.as_slice())?;

                blob_hashes.push(blob.blob_hash);
            }

            let file_metadata = FileMetadata {
                name: file_name.clone(),
                data_hashes: blob_hashes,
            };

            let id = encode(&engine.db.generate_id().unwrap()).unwrap();

            file_metadata_tree.insert(id.as_slice(), encode(&file_metadata).unwrap())?;
            file_metadata_index_tree.insert(encode(&file_name).unwrap(), id.as_slice())?;

            Ok::<(), ConflictableTransactionError<sled::Error>>(())
        }).unwrap();

    Ok(())
}

pub async fn init(tx: Sender<AppMessage>) {
    let engine = Database::open();

    let blob_table = Table::<Blob>::new(&engine, "blob_table").await;
    let blob_table_blob_hash_index = Index::new(&engine, &blob_table, "blob_table_blob_hash_index", |b| &b.blob_hash).await;

    let file_metadata_table = Table::<FileMetadata>::new(&engine, "file_metadata_table").await;
    let file_metadata_name_index = Index::new(&engine, &file_metadata_table, "file_metadata_name_index", |f| &f.name).await;    

    let mut rx = tx.subscribe();
    while let Ok(msg) = rx.recv().await {
        match msg {
            AppMessage::AddFile { responder, path, bytes } => {
                let res = add_file(&engine, &blob_table, &blob_table_blob_hash_index, &file_metadata_table, &file_metadata_name_index, &engine.blob_size, path, bytes);
                responder.take().unwrap().send(res).unwrap();
            },
            AppMessage::Quit => break,
            _ => todo!(),
        }
    }
}
