use std::{fmt::Debug, sync::Arc};
use std::marker::PhantomData;

use atomic_take::AtomicTake;
use serde::de::DeserializeOwned;
use serde::Serialize;
use sled::Tree;
use tokio::sync::broadcast::{Sender, self};

use super::{database::{Database, encode}, result::DbResult, dbmessage::DbMessage};

pub trait TableType: Serialize + DeserializeOwned + Clone + Debug + Send + Sync {}
impl<T: Serialize + DeserializeOwned + Clone + Debug + Send + Sync> TableType for T {}

pub struct Table<'a, T: TableType> {
    pub name: &'a str,
    tree: Tree,
    pub sender: Sender<DbMessage<T>>,
    phantom: PhantomData<T>
}

impl <'a, T: TableType + 'static> Table<'a, T>{
    pub async fn new(db: &'a Database, name: &'a str) -> Table<'a, T> {
        let (sender, mut rx) = broadcast::channel::<DbMessage<T>>(16);

        let tree = Database::open_tree(&db, name).unwrap();
        
        let table_tree = tree.clone();
        let table_sender = sender.clone();

        tokio::spawn(async move {
            while let Ok(msg) = rx.recv().await {
                match msg {
                    DbMessage::IndexSelect{responder, table_key }=> {
                        let value = tree.get(table_key).unwrap();
                        responder.take().unwrap().send(value).unwrap();
                    },
                    DbMessage::Insert { responder, table_key, value: _, encoded_value } => {
                        println!("Inserting to Table: {:?} | {:?}", table_key.as_slice(), encoded_value.as_slice());
                        tree.insert(table_key.as_slice(), encoded_value.as_slice()).unwrap();
                        tree.flush().unwrap();
                        responder.send(()).unwrap();
                    },
                }
            }
        });

        Self { 
            name,
            tree: table_tree,
            sender: table_sender,
            phantom: PhantomData::<T>{},
        }
    }

    pub async fn insert(db: &Database, table: &Table<'a, T>, value: T) -> DbResult<T> {
        
        let clone = value.clone();
        let table_key = Arc::new(encode(&Database::gererate_id(db)).unwrap());
        let encoded_value = Arc::new(encode(&value).unwrap());
        
        let mut rec_count = 0;
        let total = table.sender.receiver_count();
        
        let (insert_responder, mut insert_receiver) = broadcast::channel::<()>(total);

        table.sender.send(DbMessage::Insert{
            responder: insert_responder,
            table_key: table_key,
            value: Arc::new(value),
            encoded_value: encoded_value
        }).unwrap();
       
        while let Ok(_) = insert_receiver.recv().await {
           rec_count += 1; 
           if (rec_count >= total){ break; }
        };

        Ok(clone)
    }

    // fn select(&self, id: &IVec) -> DbResult<T> {
    //     if let Some(data) = self.tree.get(id)? {
    //         Ok(decode(&data)?)
    //     } else {
    //         Err(DbError::IdNotFound(decode(id).unwrap()))
    //     }
    // }
}
