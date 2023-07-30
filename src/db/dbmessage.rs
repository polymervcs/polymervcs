use std::sync::Arc;

use atomic_take::AtomicTake;
use sled::IVec;
use tokio::sync::oneshot::Sender;

#[derive(Clone, Debug)]
pub enum DbMessage<T> {
    Insert{ table_index: Arc<Vec<u8>>, value: Arc<T>, encoded_value: Arc<Vec<u8>>},

    IndexSelect(Arc<AtomicTake<Sender<Option<IVec>>>>, IVec)
}