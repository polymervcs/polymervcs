use std::{fs, hash::Hash, path::{Path, PathBuf}};

use base64::{engine::general_purpose::URL_SAFE, Engine as _};
#[cfg(feature = "non-wasm")]
use bytes::{Buf, BufMut, Bytes, BytesMut};
use dioxus::prelude::*;
use serde::{Deserialize, Serialize};

#[cfg(feature = "non-wasm")]
const BLOB_FRAME_HEADER_LEN: usize = size_of::<u64>();

/// The most bytes a blob can hold, 16 MiB. Files are cut into blobs by FastCDC, which never makes a chunk bigger than
/// this (the server creates repositories with a 10 MiB maximum), so [`Blob::decode_frame`] refuses a frame claiming
/// more rather than buffering it. A literal rather than FastCDC's `MAXIMUM_MAX`, so that a dependency update can't
/// make blobs already stored too big to download; the assertion below checks FastCDC's chunks still fit.
#[cfg(feature = "non-wasm")]
pub const MAX_BLOB_LEN: usize = 16 * 1024 * 1024;

#[cfg(feature = "non-wasm")]
const _: () = assert!(fastcdc::v2020::MAXIMUM_MAX <= MAX_BLOB_LEN);

#[derive(Eq, PartialEq, Hash, Debug, Clone, Copy)]
pub struct BlobId(blake3::Hash);

/// A blob ID is its 32 bytes, so CBOR sends it as a byte string of 32 (as an array of integers, the derived default, it
/// took up to 62). JSON has no byte strings, so there it's 32 integers.
impl Serialize for BlobId {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serde_bytes::Bytes::new(self.0.as_bytes()).serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for BlobId {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let bytes = serde_bytes::ByteArray::<{ blake3::OUT_LEN }>::deserialize(deserializer)?;
        Ok(BlobId(blake3::Hash::from_bytes(bytes.into_array())))
    }
}

impl BlobId {
    #[must_use]
    pub fn new(input: &[u8]) -> Self {
        BlobId(blake3::hash(input))
    }

    #[must_use]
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

    /// The blob's key in S3, under `prefix`. Slashes around the prefix are dropped, since object store paths can't
    /// have empty segments and S3 consoles show a folder as `name/`.
    #[must_use]
    pub fn s3_path(&self, prefix: &Option<String>) -> String {
        let [a, b, c, d, rest] = self.path_segments();
        match prefix.as_deref().map(|prefix| prefix.trim_matches('/')).filter(|prefix| !prefix.is_empty()) {
            Some(prefix) => format!("{prefix}/{a}/{b}/{c}/{d}/{rest}"),
            None => format!("{a}/{b}/{c}/{d}/{rest}"),
        }
    }

    pub fn delete(&self, blobs_dir: &Path) -> Result<(), anyhow::Error> {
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
    /// A CBOR byte string, one byte to a byte (as an array of integers, the derived default, it took up to two).
    #[serde(with = "serde_bytes")]
    pub bytes: Vec<u8>,
}

impl Blob {
    #[must_use]
    pub fn read(blob_id: &BlobId, blobs_dir: &Path) -> Option<Blob> {
        let blob_path = blobs_dir.join(blob_id.path());
        let bytes = fs::read(blob_path).ok()?;
        Some(Blob { blob_id: *blob_id, bytes })
    }

    /// Writes the blob at its path in `blobs_dir`, replacing anything there. Whether a blob is there is decided by a
    /// file being at its path ([`Blob::write_if_new`], and the client's downloads), so the bytes go to a temporary file
    /// in the same folder, which is then renamed to the blob's path: a write cut short (a full disk, the process
    /// ending) leaves no file there, and a reader never sees a blob part-written.
    #[cfg(feature = "non-wasm")]
    pub fn write(&self, blobs_dir: &Path) -> Result<(), anyhow::Error> {
        use std::io::Write as _;

        let blob_path = blobs_dir.join(self.blob_id.path());
        #[expect(clippy::unwrap_used, reason = "a blob's path is in folders under blobs_dir")]
        let folder = blob_path.parent().unwrap();
        fs::create_dir_all(folder)?;
        let mut file = tempfile::NamedTempFile::new_in(folder)?;
        file.write_all(&self.bytes)?;
        file.persist(&blob_path)?;
        Ok(())
    }

    #[cfg(feature = "non-wasm")]
    pub fn write_if_new(&self, blobs_dir: &Path) -> Result<bool, anyhow::Error> {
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
    #[must_use]
    pub fn encode_frame(data: &[u8]) -> Bytes {
        let mut frame = BytesMut::with_capacity(BLOB_FRAME_HEADER_LEN + data.len());
        frame.put_u64(data.len() as u64);
        frame.extend_from_slice(data);
        frame.freeze()
    }

    /// Takes the first blob off the front of `buf`, which holds frames made by [`Blob::encode_frame`]. Gives
    /// `Ok(None)`, and leaves `buf` as it was, until the whole frame has arrived. A frame claiming more than
    /// [`MAX_BLOB_LEN`] bytes is an error as soon as its header arrives, and also leaves `buf` as it was.
    pub fn decode_frame(buf: &mut BytesMut) -> Result<Option<Blob>, anyhow::Error> {
        let Some(header) = buf.get(..BLOB_FRAME_HEADER_LEN) else {
            return Ok(None);
        };
        let len = u64::from_be_bytes(header.try_into()?);
        let len = usize::try_from(len).ok().filter(|&len| len <= MAX_BLOB_LEN).ok_or_else(|| {
            anyhow::anyhow!("A blob frame says its blob is {len} bytes, but a blob is at most {MAX_BLOB_LEN} bytes")
        })?;
        // Can't overflow, as `len` is at most `MAX_BLOB_LEN`.
        if buf.len() < BLOB_FRAME_HEADER_LEN + len {
            return Ok(None);
        }
        buf.advance(BLOB_FRAME_HEADER_LEN);
        let bytes = buf.split_to(len).to_vec();
        Ok(Some(Blob { blob_id: BlobId::new(&bytes), bytes }))
    }
}
