use std::{fs, hash::Hash, path::PathBuf};

use base64::{engine::general_purpose::URL_SAFE, Engine as _};
use bytes::Bytes;
use serde::{Deserialize, Serialize};

use crate::pvcserror::PVCSError;

#[derive(Serialize, Deserialize, Eq, PartialEq, Hash, Debug, Clone, Copy)]
pub struct BlobId(blake3::Hash);

impl BlobId {
    pub fn new(input: &[u8]) -> Self {
        BlobId(blake3::hash(input))
    }

    pub fn path(&self) -> PathBuf {
        let base64 = URL_SAFE.encode(self.0.as_bytes());
        
        let (a, base64) = base64.split_at(2);
        let (b, base64) = base64.split_at(2);
        let (c, base64) = base64.split_at(2);
        let (d, base64) = base64.split_at(2);

        [a, b, c, d, base64].iter().collect()
    }
}

#[derive(Serialize, Deserialize, Eq, PartialEq, Debug, Clone)]
pub struct Blob {
    pub blob_id: BlobId,
    pub bytes: Bytes
}

impl Blob {
    pub fn read(path: &PathBuf, blob_id: &BlobId) -> Option<Blob> {
        let blob_path = path.join(blob_id.path());
        let Ok(bytes) = fs::read(blob_path) else {
            return None;
        };
        
        bincode::deserialize(&bytes).ok()
    }

    pub fn write(path: &PathBuf, blob: &Blob) -> Result<(), PVCSError> {
        let blob_path = path.join(blob.blob_id.path());
        fs::create_dir_all(blob_path.parent().unwrap())?;
        let bytes = bincode::serialize(&blob)?;
        fs::write(blob_path, bytes)?;
        Ok(())
    }
}