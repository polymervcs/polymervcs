//! A blob download as the client reads it: any bytes, arriving in reads of any size, through `Blob::decode_frame`.
//!
//! The first byte picks the read size (0 for one read of everything), the rest is the stream. Each call must leave the
//! buffer as it was when it gives nothing or an error, and otherwise take exactly one frame off its front: the blob's
//! length in a big-endian u64, then that many bytes, which are the blob, under the ID of their hash.

#![no_main]

use bytes::BytesMut;
use common::db::blob::{Blob, BlobId, MAX_BLOB_LEN};
use libfuzzer_sys::fuzz_target;

const HEADER_LEN: usize = size_of::<u64>();

fuzz_target!(|data: &[u8]| {
    let Some((&read_size, stream)) = data.split_first() else { return };
    let read_size = match read_size {
        0 => stream.len().max(1),
        size => usize::from(size),
    };

    let mut buf = BytesMut::new();
    for read in stream.chunks(read_size) {
        buf.extend_from_slice(read);
        loop {
            let before = buf.clone();
            match Blob::decode_frame(&mut buf) {
                Ok(None) => {
                    assert_eq!(buf, before, "nothing decoded, but the buffer changed");
                    let header = before.get(..HEADER_LEN);
                    if let Some(header) = header {
                        let len = u64::from_be_bytes(header.try_into().unwrap());
                        assert!(len <= MAX_BLOB_LEN as u64, "a frame of {len} bytes wasn't refused");
                        assert!(before.len() < HEADER_LEN + len as usize, "a whole frame wasn't decoded");
                    }
                    break;
                },
                Err(_) => {
                    assert_eq!(buf, before, "refused, but the buffer changed");
                    let header = before.get(..HEADER_LEN).expect("refused before the header arrived");
                    let len = u64::from_be_bytes(header.try_into().unwrap());
                    assert!(len > MAX_BLOB_LEN as u64, "a frame of {len} bytes was refused");
                    return;
                },
                Ok(Some(blob)) => {
                    let len = blob.bytes.len();
                    assert!(len <= MAX_BLOB_LEN);
                    assert_eq!(before[..HEADER_LEN], (len as u64).to_be_bytes(), "the header doesn't give the blob's length");
                    assert_eq!(blob.bytes, before[HEADER_LEN..HEADER_LEN + len], "the blob isn't the frame's bytes");
                    assert_eq!(buf, before[HEADER_LEN + len..], "more or less than the frame was taken");
                    assert_eq!(blob.blob_id, BlobId::new(&blob.bytes), "the ID isn't the bytes' hash");
                    assert_eq!(Blob::encode_frame(&blob.bytes), before[..HEADER_LEN + len], "the frame doesn't encode again");
                },
            }
        }
    }
});
