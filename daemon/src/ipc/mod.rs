pub mod ipc;
pub mod ops;

pub use ipc::init;

use interprocess::local_socket::{
    tokio::{prelude::*, Stream},
    GenericFilePath, GenericNamespaced,
};
use serde::{de::DeserializeOwned, Serialize};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

pub trait StreamExt {
    async fn read_serde<T: DeserializeOwned>(&mut self) -> Result<T, std::io::Error>;
    async fn write_serde<T: Serialize>(&mut self, data: &T) -> Result<(), std::io::Error>;
}

impl StreamExt for Stream {
    async fn read_serde<T: DeserializeOwned>(&mut self) -> Result<T, std::io::Error> {
        let size: u32 = self.read_u32_le().await?;

        let bytes = {
            let mut bytes = vec![0; size as usize];
            self.read_exact(&mut bytes).await?;
            bytes
        };

        let result = bincode::deserialize::<T>(&bytes).unwrap();
        Ok(result)
    }

    async fn write_serde<T: Serialize>(&mut self, data: &T) -> Result<(), std::io::Error> {
        let bytes = bincode::serialize(data).unwrap();

        self.write_u32_le(bytes.len() as u32);
        self.write_all(&bytes);

        Ok(())
    }
}
