use std::marker::PhantomData;
use std::fmt::{Debug, Display};
use std::sync::Arc;

use atomic_take::AtomicTake;
use serde::{Serialize, de::DeserializeOwned};
use sled::Tree;
use tokio::sync::broadcast::Sender;
use tokio::sync::oneshot;

use super::database::{decode, Database};
use super::dbmessage::DbMessage;
use super::table::Table;
use super::{table::TableType, result::{DbResult, DbError}, database::encode};

pub trait IndexType: Serialize + DeserializeOwned + Debug + Display{}
impl<I: Serialize + DeserializeOwned + Debug + Display> IndexType for I {}

pub struct Index<T: TableType, I: IndexType> {
    pub(crate) tree: Tree,
    pub(crate) getter: Arc<dyn Fn(&T) -> &I + Send + Sync + 'static>,  
    pub(crate) sender: Sender<DbMessage<T>>,
    pub(crate) phantom_t: PhantomData<T>,
    pub(crate) phantom_i: PhantomData<I>,
}

impl<'a, T: TableType + 'static, I: IndexType> Index<T, I> {

    pub async fn new(db: &Database, table: &Table<'a, T>, name: &'a str, getter: impl Fn(&T) -> &I + Send + Sync + 'static) -> Index<T, I> {
        
        let tree = db.db.open_tree(&format!("{}_idx_{}", table.name, name)).unwrap();
        let index_tree = tree.clone();

        let getter = Arc::new(getter);

        let mut rx = table.sender.clone().subscribe();
        
        let inner_getter = getter.clone();
        tokio::spawn(async move {
            while let Ok(msg) = rx.recv().await {
                match msg {
                    DbMessage::IndexSelect {responder: _, table_key: _}  => {},
                    DbMessage::Insert { responder, table_key, value, encoded_value: _ } => {
                        let index = inner_getter(&value);
                        let index_key = encode(index).unwrap();
                        println!("Inserting Index: {:?} | {:?}", index_key.as_slice(), table_key.as_slice());
                        tree.insert(index_key.as_slice(), table_key.as_slice()).unwrap();
                        tree.flush().unwrap();
                        responder.send(()).unwrap();
                    },
                }
            }
        });        
        
        Index::<T, I> { 
            tree: index_tree,
            sender: table.sender.clone(),
            getter,
            phantom_t: PhantomData,
            phantom_i: PhantomData,
        }
    }

    pub async fn select(index: &Index::<T, I>, query: I) -> DbResult<T> where T: Send {
        let key = encode(&query).unwrap();
        if let Some(id) = index.tree.get(key)? {
            
            println!("Select: Found Index: {} | {:?}", query, id);

            let (response_tx, response_rx) = oneshot::channel();
          
            index.sender.send(DbMessage::IndexSelect{
                responder: Arc::new(AtomicTake::new(response_tx)),
                table_key: id.clone()
            }).unwrap();
            
            match response_rx.await {
                Ok(option) => match option {
                    Some(ivec) => decode(&ivec),
                    None => Err(DbError::IdNotFound(decode(&id.to_vec()).unwrap())),
                }
                Err(err) => Err(DbError::Recv(err))
            }
        } else {
            Err(DbError::QueryNotFound(query.to_string()))
        }
    }
}