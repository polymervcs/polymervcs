use fastcdc::v2020::{FastCDC};
use serde::{Serialize, Deserialize};
use sled::{Db, Tree, Transactional, transaction::ConflictableTransactionError, Error};
use uuid::Uuid;
use std::fs;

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
    pub fn upload<P: AsRef<std::path::Path>>(&self, path: P) {
        let contents = fs::read(&path).unwrap();

        (&self.blobs, &self.files).transaction(|(blobs, files)| {
            let chunker = FastCDC::new(
                &contents,
                self.blob_size.min,
                self.blob_size.average,
                self.blob_size.max
            );
            
            let mut blob_hashes = Vec::new();
            for chunk in chunker {
                let data = &contents[chunk.offset..chunk.offset+chunk.length];

                let blobHash = BlobHash {
                    hash: chunk.hash.clone(),
                    data_size: u16::try_from(data.len()).unwrap()
                };

                blobs.insert(bincode::serialize(&blobHash).unwrap(), data)?;
                blob_hashes.push(blobHash);
            }

            let metadata = FileMetadata {
                name: String::from(&path.as_ref().file_name().unwrap().to_str().unwrap().to_owned()),
                data_hashes: blob_hashes,
            };

            for data_hash in &metadata.data_hashes {
                println!("Hash: {} | size: {}", data_hash.hash, data_hash.data_size);
            }

            files.insert(Uuid::new_v4().as_bytes(), bincode::serialize(&metadata).unwrap()).unwrap();

            Ok::<(), ConflictableTransactionError<Error>>(())
        }).unwrap(); 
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

pub fn init() -> Database {
    let db = sled::open(".vc").unwrap();
    let blobs = db.open_tree("blobs").unwrap();
    let files = db.open_tree("files").unwrap();

    let database = Database {  
        db: db,

        blobs: blobs,
        blob_size: BlobSize {
            min: 512/4,
            average: 2048/4,
            max: 8192/4
        },
        files: files,
    };

    database
}
