use std::process::id;
use std::{fmt::Debug, sync::Arc};
use std::marker::PhantomData;

use atomic_take::AtomicTake;
use serde::de::DeserializeOwned;
use serde::Serialize;
use sled::{Tree, IVec};
use tokio::sync::{broadcast::{Sender, self}, oneshot};

use super::{database::{Database, encode, decode}, result::{DbResult, DbError}, index::{Index, IndexType}, dbmessage::DbMessage};

pub trait TableType: Serialize + DeserializeOwned + Clone + Debug + Send + Sync {}
impl<T: Serialize + DeserializeOwned + Clone + Debug + Send + Sync> TableType for T {}

pub struct Table<'a, T: TableType> {
    db: &'a Database,
    name: &'a str,
    tree: Tree,
    sender: Sender<DbMessage<T>>,
    phantom: PhantomData<T>
}

impl <'a, T: TableType + 'static> Table<'a, T>{
    pub async fn new(db: &'a Database, name: &'a str) -> Table<'a, T> {
        let (sender, mut rx) = broadcast::channel::<DbMessage<T>>(16);

        let tree = db.open_tree(name).unwrap();
        
        let table_tree = tree.clone();
        let table_sender = sender.clone();

        tokio::spawn(async move {
            while let Ok(msg) = rx.recv().await {
                match msg {
                    DbMessage::IndexSelect(responder, id) => {
                        let res = tree.get(id.as_ref() ).unwrap();
                        responder.take().unwrap().send(res).unwrap();
                    },
                    DbMessage::Insert { table_index, value: _, encoded_value } => {
                        tree.insert(table_index.as_slice(), encoded_value.as_slice()).unwrap();
                        println!("Inserting into Table");
                    },
                }
            }
        });

        Self { 
            db,
            name,
            tree: table_tree,
            sender: table_sender,
            phantom: PhantomData::<T>{},
        }
    }

    pub async fn new_index<I: IndexType>(&self, name: &'a str, getter: impl Fn(&T) -> &I + Send + Sync + 'static) -> Index<T, I> {
        
        let tree = self.db.open_tree(&format!("{}_idx_{}", self.name, name)).unwrap();
        let index_tree = tree.clone();

        let getter = Arc::new(getter);

        let mut rx = self.sender.clone().subscribe();
        
        let inner_getter = getter.clone();
        tokio::spawn(async move {
            while let Ok(msg) = rx.recv().await {
                match msg {
                    DbMessage::IndexSelect(responder, id) => {
                        let res = tree.get(id.as_ref() ).unwrap();
                        responder.take().unwrap().send(res).unwrap();
                    },
                    DbMessage::Insert { table_index, value, encoded_value: _ } => {
                        let index = inner_getter(&value);
                        println!("Inserting Index: {index}");
                        tree.insert(encode(index).unwrap(), table_index.as_slice()).unwrap();
                    },
                }
            }
        });        
        
        Index::<T, I> { 
            tree: index_tree,
            sender: self.sender.clone(),
            getter,
            phantom_t: PhantomData,
            phantom_i: PhantomData,
        }
    }

    pub fn insert(&self, value: T) -> DbResult<T> {
        
        let clone = value.clone();
        let table_index = Arc::new(encode(&self.db.gererate_id()).unwrap());
        let encoded_value = Arc::new(encode(&value).unwrap());

        self.sender.send(DbMessage::Insert{
            table_index: table_index,
            value: Arc::new(value),
            encoded_value: encoded_value
        })?;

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
