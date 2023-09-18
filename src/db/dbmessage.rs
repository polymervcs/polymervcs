use std::sync::Arc;

use atomic_take::AtomicTake;
use sled::IVec;
use tokio::sync::{broadcast, oneshot};

#[derive(Clone, Debug)]
pub enum DbMessage<T> {
    Insert{
        responder: broadcast::Sender<()>,
        table_key: Arc<Vec<u8>>,
        value: Arc<T>,
        encoded_value: Arc<Vec<u8>>
    },

    IndexSelect{
        responder: Arc<AtomicTake<oneshot::Sender<Option<IVec>>>>,
        table_key: IVec
    }
}