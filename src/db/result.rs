use thiserror::Error;

use super::dbmessage::DbMessage;

#[derive(Error, Debug)]
pub enum DbError<T> {
    #[error("sled error")]
    Sled(#[from] sled::Error),
    #[error("serializer error")]
    Serializer(#[from] bincode::Error),

    #[error("query not found")]
    QueryNotFound(String),
    #[error("id not found")]
    IdNotFound(u64),

    #[error("tokio send error")]
    Tokio(#[from] tokio::sync::broadcast::error::SendError<DbMessage<T>>),
    #[error("tokio send error")]
    Recv(#[from] tokio::sync::oneshot::error::RecvError),
}

pub type DbResult<T> = Result<T, DbError<T>>;