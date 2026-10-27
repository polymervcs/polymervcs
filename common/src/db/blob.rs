use std::{fs, hash::Hash, path::PathBuf};

use base64::{engine::general_purpose::URL_SAFE, Engine as _};
#[cfg(feature = "non-wasm")]
use bytes::{Buf, BufMut, Bytes, BytesMut};
use dioxus::prelude::*;
use serde::{Deserialize, Serialize};

#[cfg(feature = "non-wasm")]
const BLOB_FRAME_HEADER_LEN: usize = size_of::<u64>();

#[derive(Serialize, Deserialize, Eq, PartialEq, Hash, Debug, Clone, Copy)]
pub struct BlobId(blake3::Hash);

impl BlobId {
    pub fn new(input: &[u8]) -> Self {
        BlobId(blake3::hash(input))
    }

    pub fn path(&self) -> PathBuf {
        self.path_segments().into_iter().collect()
    }

    fn path_segments(&self) -> [String; 5] {
        let base64 = self.to_string();
        let (a, base64) = base64.split_at(2);
        let (b, base64) = base64.split_at(2);
        let (c, base64) = base64.split_at(2);
        let (d, base64) = base64.split_at(2);

        [a.to_string(), b.to_string(), c.to_string(), d.to_string(), base64.to_string()]
    }

    pub fn s3_path(&self, prefix: &Option<String>) -> String {
        let [a, b, c, d, rest] = self.path_segments();
        match prefix {
            Some(prefix) => format!("{prefix}/{a}/{b}/{c}/{d}/{rest}"),
            None => format!("{a}/{b}/{c}/{d}/{rest}"),
        }
    }

    pub fn delete(&self, blobs_dir: &PathBuf) -> Result<(), anyhow::Error> {
        let blob_path = blobs_dir.join(self.path());
        match fs::remove_file(&blob_path) {
            Ok(()) => Ok(()),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(err) => Err(err.into()),
        }
    }
}

impl std::fmt::Display for BlobId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&URL_SAFE.encode(self.0.as_bytes()))
    }
}

impl std::str::FromStr for BlobId {
    type Err = anyhow::Error;

    fn from_str(blob_id: &str) -> Result<Self, Self::Err> {
        let bytes: [u8; blake3::OUT_LEN] = URL_SAFE.decode(blob_id)?
            .try_into()
            .map_err(|_| anyhow::anyhow!("A blob id must decode to {} bytes", blake3::OUT_LEN))?;
        Ok(BlobId(blake3::Hash::from_bytes(bytes)))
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
        let bytes = fs::read(blob_path).ok()?;
        Some(Blob { blob_id: *blob_id, bytes })
    }

    pub fn write(&self, blobs_dir: &PathBuf) -> Result<(), anyhow::Error> {
        let blob_path = blobs_dir.join(self.blob_id.path());
        fs::create_dir_all(blob_path.parent().unwrap())?;
        fs::write(blob_path, &self.bytes)?;
        Ok(())
    }

    pub fn write_if_new(&self, blobs_dir: &PathBuf) -> Result<bool, anyhow::Error> {
        if blobs_dir.join(self.blob_id.path()).try_exists()? {
            return Ok(false);
        }
        self.write(blobs_dir)?;
        Ok(true)
    }
}

// Blobs are streamed as their length (a big-endian u64) followed by their bytes. No id is sent,
// the receiver hashes the bytes instead, which also checks they arrived intact.
#[cfg(feature = "non-wasm")]
impl Blob {
    pub fn encode_frame(data: &[u8]) -> Bytes {
        let mut frame = BytesMut::with_capacity(BLOB_FRAME_HEADER_LEN + data.len());
        frame.put_u64(data.len() as u64);
        frame.extend_from_slice(data);
        frame.freeze()
    }

    pub fn decode_frame(buf: &mut BytesMut) -> Option<Blob> {
        let len = u64::from_be_bytes(buf.get(..BLOB_FRAME_HEADER_LEN)?.try_into().ok()?) as usize;
        if buf.len() < BLOB_FRAME_HEADER_LEN + len {
            return None;
        }
        buf.advance(BLOB_FRAME_HEADER_LEN);
        let bytes = buf.split_to(len).to_vec();
        Some(Blob { blob_id: BlobId::new(&bytes), bytes })
    }
}
