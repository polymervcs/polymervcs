use std::{fs, hash::Hash, path::PathBuf};

use base64::{engine::general_purpose::URL_SAFE, Engine as _};
use serde::{Deserialize, Serialize};

use crate::{pvcserror::PVCSError, BLOBS_DIR};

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

    pub fn url_segments(&self) -> Vec<String>{
        let base64 = URL_SAFE.encode(self.0.as_bytes());
        let (a, base64) = base64.split_at(2);
        let (b, base64) = base64.split_at(2);
        let (c, base64) = base64.split_at(2);
        let (d, base64) = base64.split_at(2);

        vec![BLOBS_DIR.into(), a.to_string(), b.to_string(), c.to_string(), d.to_string(), base64.to_string()]
    }

    pub fn s3_path(&self, prefix: &Option<String>) -> String {
        let base64 = URL_SAFE.encode(self.0.as_bytes());
        let (a, base64) = base64.split_at(2);
        let (b, base64) = base64.split_at(2);
        let (c, base64) = base64.split_at(2);
        let (d, base64) = base64.split_at(2);
        
        if let Some(prefix) = prefix {
            format!("{}/{}/{}/{}/{}/{}", prefix, a, b, c, d, base64)
        } else {
            format!("{}/{}/{}/{}/{}", a, b, c, d, base64)
        }
    }
}

#[derive(Serialize, Deserialize, Eq, PartialEq, Debug, Clone, Hash)]
pub struct Blob {
    pub blob_id: BlobId,
    pub bytes: Vec<u8>,
}

impl Blob {
    pub fn read(blob_id: &BlobId, blobs_dir: &PathBuf) -> Option<Blob> {
        let blob_path = blobs_dir.join(blob_id.path());
        let Ok(bytes) = fs::read(blob_path) else {
            return None;
        };
        
        tracing::debug!("bytes.len() {:?}", bytes.len());
        Some(postcard::from_bytes(&bytes).unwrap())
    }

    pub fn write(&self, blobs_dir: &PathBuf) -> Result<(), PVCSError> {
        let blob_path = blobs_dir.join(self.blob_id.path());
        fs::create_dir_all(blob_path.parent().unwrap())?;
        let bytes = postcard::to_stdvec(&self).unwrap();
        fs::write(blob_path, bytes)?;
        Ok(())
    }
}