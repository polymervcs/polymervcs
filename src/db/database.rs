use std::time::Duration;

use crate::appmessage::AppMessage;

use bincode::Options;
use bytes::{Bytes, Buf};
use serde::{Serialize, Deserialize, de::DeserializeOwned};
use sled::{Db, Tree, IVec};
use tokio::{sync::broadcast::Sender, time};

use super::{table::Table, index::Index, result::DbResult};

struct BlobSize {
    min: u32,
    average: u32,
    max: u32
}

#[derive(Serialize, Deserialize, Debug, Clone)]
struct FileMetadata {
    name: String,

    data_hashes: Vec<BlobHash>,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
struct BlobHash {
    hash: u64,
    data_size: u16,
}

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

    pub fn upload(&self, path: String, bytes: Bytes) -> Result<(), ()> {
        
        // (&self.blobs, &self.files).transaction(move |(blobs, files)| {

        //     let chunker = StreamCDC::new(
        //         bytes.clone().reader(),
        //         self.blob_size.min,
        //         self.blob_size.average,
        //         self.blob_size.max
        //     );
            
        //     let mut blob_hashes = Vec::new();
        //     for chunk in chunker.filter_map(|c| c.ok()) {

        //         let start = chunk.offset as usize;
        //         let end = start + chunk.length as usize;

        //         let data = &bytes[start..end];

        //         let blob_hash = BlobHash {
        //             hash: chunk.hash,
        //             data_size: u16::try_from(data.len()).unwrap()
        //         };

        //         blobs.insert(bincode::serialize(&blob_hash).unwrap(), data)?;
        //         blob_hashes.push(blob_hash);
        //     }

        //     let metadata = FileMetadata {
        //         name: path.clone(),
        //         data_hashes: blob_hashes,
        //     };

        //     files.insert(Uuid::new_v4().as_bytes(), bincode::serialize(&metadata).unwrap()).unwrap();

        //     Ok::<(), ConflictableTransactionError<Error>>(())
        // }).unwrap();

        Ok(())
    }

    pub fn download<P: AsRef<std::path::Path>>(&self, path: P) { //-> Vec<u8> {
        // let get = &self.files.first().unwrap().unwrap().1.to_vec();
        // let metadata = bincode::deserialize::<FileMetadata>(&get).unwrap();

        // let mut file = Vec::new();
        // for blob_hash in &metadata.data_hashes {
        //     for blob in self.blobs.get(bincode::serialize(&blob_hash).unwrap()).unwrap().unwrap().to_vec() {
        //         file.push(blob);
        //     }
        // }

        // file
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

impl Drop for Database {
    fn drop(&mut self) {
        self.db.flush().unwrap();
    }
}

#[derive(Serialize, Deserialize, Debug, Clone)]
struct Person {
    first_name: String,
    last_name: String,
}

pub async fn init(tx: Sender<AppMessage>) {
    let database = Database::open();

    let person_table = Table::<Person>::new(&database, "blob_table").await;

    let first_name_index = Index::new(&database, &person_table, "first_name", |t| &t.first_name).await; 

    Table::insert(&database, &person_table, Person { first_name: "Andrew".to_owned(), last_name: "Macdonald".to_owned() }).await.unwrap();
    Table::insert(&database, &person_table, Person { first_name: "Kelvin".to_owned(), last_name: "Put".to_owned() }).await.unwrap();

    println!("{:#?}", Index::select(&first_name_index, "Andrew".to_owned()).await);
    println!("{:#?}", Index::select(&first_name_index, "Kelvin".to_owned()).await);

    // let mut rx = tx.subscribe();
    // while let Ok(msg) = rx.recv().await {
    //     match msg {
    //         AppMessage::Upload { responder, path, bytes } => {
    //             let res = database.upload(path, bytes);
    //             let _ = responder.take().unwrap().send(res);
    //         },
    //         AppMessage::Quit => break,
    //         _ => todo!(),
    //     }
    // }
}
