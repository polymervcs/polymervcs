use crate::appmessage::AppMessage;
use bytes::{Bytes, Buf};
use fastcdc::v2020::StreamCDC;
use serde::{Serialize, Deserialize};
use sled::{Db, Tree, Transactional, transaction::ConflictableTransactionError, Error, IVec};
use tokio::sync::broadcast::{Sender};
use uuid::Uuid;

struct BlobSize {
    min: u32,
    average: u32,
    max: u32
}

#[derive(Serialize, Deserialize)]
struct FileMetadata {
    name: String,

    data_hashes: Vec<BlobHash>,
}

#[derive(Serialize, Deserialize)]
struct BlobHash {
    hash: u64,
    data_size: u16,
}

pub struct Database {
    db: Db,

    blobs: Tree,
    blob_size: BlobSize,

    files: Tree,
}

impl Database {    
    pub fn upload(&self, path: String, bytes: Bytes) -> Result<(), ()> {
        
        (&self.blobs, &self.files).transaction(move |(blobs, files)| {

            let chunker = StreamCDC::new(
                bytes.clone().reader(),
                self.blob_size.min,
                self.blob_size.average,
                self.blob_size.max
            );
            
            let mut blob_hashes = Vec::new();
            for chunk in chunker.filter_map(|c| c.ok()) {

                let start = chunk.offset as usize;
                let end = start + chunk.length as usize;

                let data = &bytes[start..end];

                let blob_hash = BlobHash {
                    hash: chunk.hash,
                    data_size: u16::try_from(data.len()).unwrap()
                };

                blobs.insert(bincode::serialize(&blob_hash).unwrap(), data)?;
                blob_hashes.push(blob_hash);
            }

            let metadata = FileMetadata {
                name: path.clone(),
                data_hashes: blob_hashes,
            };

            files.insert(Uuid::new_v4().as_bytes(), bincode::serialize(&metadata).unwrap()).unwrap();

            Ok::<(), ConflictableTransactionError<Error>>(())
        }).unwrap();

        Ok(())
    }

    pub fn download<P: AsRef<std::path::Path>>(&self, path: P) -> Vec<u8> {
        let get = &self.files.first().unwrap().unwrap().1.to_vec();
        let metadata = bincode::deserialize::<FileMetadata>(&get).unwrap();

        let mut file = Vec::new();
        for blob_hash in &metadata.data_hashes {
            for blob in self.blobs.get(bincode::serialize(&blob_hash).unwrap()).unwrap().unwrap().to_vec() {
                file.push(blob);
            }
        }

        file
    }
}

impl Drop for Database {
    fn drop(&mut self) {
        self.db.flush().unwrap();
    }
}

fn get_or_default<K: AsRef<[u8]>>(tree: &Tree, key: &[u8], default: &[u8]) -> IVec {
    if tree.contains_key(key).unwrap() {
        tree.get(key).unwrap().unwrap()
    } else {
        tree.insert(key, default).unwrap().unwrap()
    }
}

pub async fn init(tx: Sender<AppMessage>) {
    let db = sled::open(".vc").unwrap();
    let config = db.open_tree("config").unwrap();
    let blobs = db.open_tree("blobs").unwrap();
    let files = db.open_tree("files").unwrap();

    let blob_size_min = get_or_default::<String>(&config, b"blob_size_min", &u32::to_be_bytes(128));
    let blob_size_average = get_or_default::<String>(&config, b"blob_size_average", &u32::to_be_bytes(512));
    let blob_size_max = get_or_default::<String>(&config, b"blob_size_max", &u32::to_be_bytes(2048));

    let blob_size_min = bincode::deserialize::<u32>(&blob_size_min).unwrap();
    let blob_size_average = bincode::deserialize::<u32>(&blob_size_average).unwrap();
    let blob_size_max = bincode::deserialize::<u32>(&blob_size_max).unwrap();

    let database = Database {  
        db: db,

        blobs: blobs,
        blob_size: BlobSize {
            min: blob_size_min,
            average: blob_size_average,
            max: blob_size_max
        },
        files: files,
    };

    let mut rx = tx.subscribe();
    while let Ok(msg) = rx.recv().await {
        match msg {
            AppMessage::Upload { responder, path, bytes } => {
                let res = database.upload(path, bytes);
                let _ = responder.take().unwrap().send(res);
            },
            AppMessage::Quit => break,
            _ => todo!(),
        }
    }
}
