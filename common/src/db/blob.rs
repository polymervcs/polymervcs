use std::{fs, path::PathBuf};

use base64::{engine::general_purpose::URL_SAFE, Engine as _};
use bytes::Bytes;
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Eq, PartialEq, Debug, Clone, Copy)]
pub struct BlobId(blake3::Hash);

impl BlobId {
    pub fn new(input: &[u8]) -> Self {
        BlobId(blake3::hash(input))
    }
}

#[derive(Serialize, Deserialize, Eq, PartialEq, Debug)]
pub struct Blob {
    pub blob_id: BlobId,
    pub bytes: Bytes
}

impl Blob {
    pub fn read(path: &PathBuf, blob_id: &BlobId) -> Option<Blob> {
        let blob_path = Self::blob_path(path, blob_id);
        let Ok(bytes) = fs::read(blob_path) else {
            return None;
        };
        
        bincode::deserialize(&bytes).ok()
    }

    pub fn write(path: &PathBuf, blob: Blob) {
        let blob_path = Self::blob_path(path, &blob.blob_id);
        fs::create_dir_all(blob_path.parent().unwrap()).unwrap();
        let bytes = bincode::serialize(&blob).unwrap();
        fs::write(blob_path, bytes).unwrap();
    }

    fn blob_path(path: &PathBuf, blob_id: &BlobId) -> PathBuf{
        let base64 = URL_SAFE.encode(blob_id.0.as_bytes());
        
        let (a, base64) = base64.split_at(2);
        let (b, base64) = base64.split_at(2);
        let (c, base64) = base64.split_at(2);
        let (d, base64) = base64.split_at(2);

        path.join(a).join(b).join(c).join(d).join(base64)
    }
}