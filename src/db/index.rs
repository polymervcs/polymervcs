use std::marker::PhantomData;
use std::fmt::{Debug, Display};
use std::sync::Arc;

use atomic_take::AtomicTake;
use serde::{Serialize, de::DeserializeOwned};
use sled::Tree;
use tokio::sync::broadcast::Sender;
use tokio::sync::oneshot;

use super::database::decode;
use super::dbmessage::DbMessage;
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

impl<'a, T: TableType, I: IndexType> Index<T, I> {
    pub async fn select(&self, query: I) -> DbResult<T> where T: Send {
        let key = encode(&query).unwrap();
        if let Some(id) = self.tree.get(key)? {
            
            let (response_tx, response_rx) = oneshot::channel();
          
            self.sender.send(DbMessage::IndexSelect(Arc::new(AtomicTake::new(response_tx)), id.clone())).unwrap();
            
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