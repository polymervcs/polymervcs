//! `BlobId` and blob frames: how blobs are named in blob stores, and how a blob download is cut back into blobs.

use std::path::{Component, PathBuf};

use base64::{
    Engine as _,
    engine::general_purpose::{STANDARD, URL_SAFE},
};
use bytes::{BufMut, BytesMut};
use common::db::blob::{Blob, BlobId, MAX_BLOB_LEN};
use proptest::{prelude::*, sample::Index};
use rstest::rstest;

/// The ID of the empty blob: the BLAKE3 hash of no bytes, in URL-safe base64. IDs name the files in every workspace's
/// and server's blob store, so their format can't change.
const EMPTY_BLOB_ID: &str = "rxNJufX5oaagQE3qNtzJSZvLJcmtwRK3zJqTyuQfMmI=";

/// What `from_str` says about base64 that doesn't decode to 32 bytes.
const WRONG_LENGTH: &str = "A blob id must decode to 32 bytes";

#[test]
fn an_id_is_the_url_safe_base64_of_the_blake3_hash() {
    assert_eq!(BlobId::new(b"").to_string(), EMPTY_BLOB_ID);
    assert_eq!(BlobId::new(b"abc").to_string(), URL_SAFE.encode(blake3::hash(b"abc").as_bytes()));
}

#[test]
fn an_id_parses_back() -> Result<(), anyhow::Error> {
    assert_eq!(EMPTY_BLOB_ID.parse::<BlobId>()?, BlobId::new(b""));
    Ok(())
}

#[rstest]
#[case::empty("", Some(WRONG_LENGTH))]
#[case::too_short(URL_SAFE.encode([7; 31]), Some(WRONG_LENGTH))]
#[case::too_long(URL_SAFE.encode([7; 33]), Some(WRONG_LENGTH))]
#[case::hex(blake3::hash(b"").to_hex().to_string(), Some(WRONG_LENGTH))]
#[case::without_padding(EMPTY_BLOB_ID.trim_end_matches('=').to_owned(), None)]
#[case::standard_alphabet(STANDARD.encode([0xfb; 32]), None)]
// 32 bytes are 256 bits, and 43 base64 characters are 258: the last 2 must be 0, so each ID has one text.
#[case::trailing_bits_set(format!("{}B=", "A".repeat(42)), None)]
#[case::surrounding_whitespace(format!(" {EMPTY_BLOB_ID} "), None)]
fn refused(#[case] text: String, #[case] message: Option<&str>) {
    let err = text.parse::<BlobId>().expect_err("refused");
    if let Some(message) = message {
        assert_eq!(err.to_string(), message);
    }
}

#[test]
fn the_standard_alphabet_test_case_differs_only_in_its_alphabet() {
    // Makes sure `refused`'s `standard_alphabet` case is refused for its `+` and `/`, not for something else.
    let standard = STANDARD.encode([0xfb; 32]);
    assert!(standard.contains('+') && standard.contains('/'), "{standard}");
    assert_eq!(standard.replace('+', "-").replace('/', "_"), URL_SAFE.encode([0xfb; 32]));
    assert!(URL_SAFE.encode([0xfb; 32]).parse::<BlobId>().is_ok());
}

#[test]
fn path_is_four_two_character_folders_then_the_rest_of_the_id() {
    let path: PathBuf = ["rx", "NJ", "uf", "X5", "oaagQE3qNtzJSZvLJcmtwRK3zJqTyuQfMmI="].iter().collect();
    assert_eq!(BlobId::new(b"").path(), path);
}

#[rstest]
#[case::none(None, "rx/NJ/uf/X5/oaagQE3qNtzJSZvLJcmtwRK3zJqTyuQfMmI=")]
#[case::prefix(Some("pvcs"), "pvcs/rx/NJ/uf/X5/oaagQE3qNtzJSZvLJcmtwRK3zJqTyuQfMmI=")]
#[case::nested_prefix(Some("team/pvcs"), "team/pvcs/rx/NJ/uf/X5/oaagQE3qNtzJSZvLJcmtwRK3zJqTyuQfMmI=")]
// The slashes around a prefix are dropped, as S3 consoles show a folder as `pvcs/`.
#[case::leading_slash(Some("/pvcs"), "pvcs/rx/NJ/uf/X5/oaagQE3qNtzJSZvLJcmtwRK3zJqTyuQfMmI=")]
#[case::trailing_slash(Some("pvcs/"), "pvcs/rx/NJ/uf/X5/oaagQE3qNtzJSZvLJcmtwRK3zJqTyuQfMmI=")]
#[case::slashes_around(Some("/team/pvcs/"), "team/pvcs/rx/NJ/uf/X5/oaagQE3qNtzJSZvLJcmtwRK3zJqTyuQfMmI=")]
#[case::empty(Some(""), "rx/NJ/uf/X5/oaagQE3qNtzJSZvLJcmtwRK3zJqTyuQfMmI=")]
#[case::only_a_slash(Some("/"), "rx/NJ/uf/X5/oaagQE3qNtzJSZvLJcmtwRK3zJqTyuQfMmI=")]
fn s3_path(#[case] prefix: Option<&str>, #[case] key: &str) -> Result<(), anyhow::Error> {
    let s3_path = BlobId::new(b"").s3_path(&prefix.map(str::to_owned));
    // The server parses it into an object store path, which refuses an empty segment (`pvcs//rx`).
    #[cfg(feature = "server")]
    assert_eq!(object_store::path::Path::parse(&s3_path)?.as_ref(), key);
    assert_eq!(s3_path, key);
    Ok(())
}

#[test]
fn a_frame_is_the_length_as_a_big_endian_u64_then_the_bytes() {
    assert_eq!(Blob::encode_frame(b"abc")[..], [0, 0, 0, 0, 0, 0, 0, 3, b'a', b'b', b'c']);
}

#[rstest]
#[case::empty(Vec::new())]
#[case::short(b"abc".to_vec())]
#[case::every_byte_value((0..=255).collect())]
#[case::largest(vec![0x5a; MAX_BLOB_LEN])]
fn a_frame_decodes_to_its_blob(#[case] bytes: Vec<u8>) -> Result<(), anyhow::Error> {
    let mut buf = BytesMut::from(&Blob::encode_frame(&bytes)[..]);
    let blob = Blob::decode_frame(&mut buf)?.expect("a whole frame");
    assert_eq!(blob.blob_id, BlobId::new(&bytes));
    // Not `assert_eq!`, which would print 16 MiB for the largest case.
    assert!(blob.bytes == bytes, "the blob's bytes differ");
    assert!(buf.is_empty(), "{} bytes left over", buf.len());
    Ok(())
}

#[test]
fn a_partial_frame_gives_nothing_and_leaves_the_buffer_as_it_was() -> Result<(), anyhow::Error> {
    let frame = Blob::encode_frame(b"hello");
    for len in 0..frame.len() {
        let mut buf = BytesMut::from(&frame[..len]);
        assert_eq!(Blob::decode_frame(&mut buf)?, None, "the first {len} bytes");
        assert_eq!(buf, frame[..len], "the first {len} bytes");
    }
    Ok(())
}

#[test]
fn frames_decode_one_at_a_time() -> Result<(), anyhow::Error> {
    let mut buf = BytesMut::new();
    for bytes in [&b"first"[..], b"", b"third"] {
        buf.extend_from_slice(&Blob::encode_frame(bytes));
    }
    // The third frame is missing its last byte.
    buf.truncate(buf.len() - 1);

    let bytes = |blob: Option<Blob>| blob.map(|blob| blob.bytes);
    assert_eq!(bytes(Blob::decode_frame(&mut buf)?), Some(b"first".to_vec()));
    assert_eq!(bytes(Blob::decode_frame(&mut buf)?), Some(Vec::new()));
    assert_eq!(bytes(Blob::decode_frame(&mut buf)?), None);
    assert_eq!(buf, Blob::encode_frame(b"third")[..12]);
    Ok(())
}

/// A buffer holding a frame header that claims `len` bytes, followed by `bytes_after` bytes.
fn header_claiming(len: u64, bytes_after: usize) -> BytesMut {
    let mut buf = BytesMut::new();
    buf.put_u64(len);
    buf.put_bytes(0x5a, bytes_after);
    buf
}

#[rstest]
fn the_largest_frame_waits_for_its_bytes(#[values(0, 100, MAX_BLOB_LEN - 1)] bytes_after: usize) -> Result<(), anyhow::Error> {
    let mut buf = header_claiming(MAX_BLOB_LEN.try_into()?, bytes_after);
    let before = buf.clone();
    assert_eq!(Blob::decode_frame(&mut buf)?, None);
    assert!(buf == before, "the buffer changed");
    Ok(())
}

/// Bug B1: these panicked (in debug builds, adding the header length overflowed; in release builds, `u64::MAX - 7`
/// wrapped to 0, passed the length check, and `split_to` panicked), and a length that fit was buffered however big.
#[rstest]
#[case::one_byte_too_many(MAX_BLOB_LEN as u64 + 1)]
#[case::four_gib(1 << 32)]
#[case::top_bit_set(1 << 63)]
#[case::wrapping_to_0_when_the_header_is_added(u64::MAX - 7)]
#[case::max(u64::MAX)]
fn a_frame_claiming_more_than_a_blob_can_hold_is_refused(#[case] len: u64, #[values(0, 100)] bytes_after: usize) {
    let mut buf = header_claiming(len, bytes_after);
    let before = buf.clone();
    let err = Blob::decode_frame(&mut buf).expect_err("refused");
    assert_eq!(err.to_string(), format!("A blob frame says its blob is {len} bytes, but a blob is at most 16777216 bytes"));
    assert_eq!(buf, before);
}

/// Turns an `anyhow::Error` into a proptest failure.
fn fail(err: anyhow::Error) -> TestCaseError {
    TestCaseError::fail(format!("{err:#}"))
}

proptest! {
    #[test]
    fn ids_parse_back(bytes in any::<Vec<u8>>()) {
        let id = BlobId::new(&bytes);
        prop_assert_eq!(id.to_string().parse::<BlobId>().map_err(fail)?, id);
    }

    /// Any 32 bytes are an ID, not only the hashes of blobs a test can find.
    #[test]
    fn any_32_bytes_parse_and_display_unchanged(bytes in any::<[u8; 32]>()) {
        let text = URL_SAFE.encode(bytes);
        prop_assert_eq!(text.parse::<BlobId>().map_err(fail)?.to_string(), text);
    }

    /// An ID has only one text, so only one path in a blob store: no other text parses to it.
    #[test]
    fn accepted_ids_display_unchanged(text in "[A-Za-z0-9_-]{43}=") {
        if let Ok(id) = text.parse::<BlobId>() {
            prop_assert_eq!(id.to_string(), text);
        }
    }

    #[test]
    fn paths_are_four_two_character_folders_then_the_rest(bytes in any::<Vec<u8>>()) {
        let id = BlobId::new(&bytes);
        let segments: Vec<String> = id.path().components().map(|component| match component {
            Component::Normal(segment) => segment.to_str().expect("UTF-8").to_owned(),
            other => panic!("{other:?} in {:?}", id.path()),
        }).collect();
        prop_assert_eq!(segments.iter().map(String::len).collect::<Vec<_>>(), [2, 2, 2, 2, 36]);
        prop_assert_eq!(segments.concat(), id.to_string());
    }

    /// A download arrives in network reads of any size, so frames split anywhere, even inside a header, must come
    /// out as the same blobs. This is the loop `download_blob_batch` runs.
    #[test]
    fn frames_split_anywhere_decode_to_the_same_blobs(
        blobs in prop::collection::vec(prop::collection::vec(any::<u8>(), 0..64), 0..10),
        splits in prop::collection::vec(any::<Index>(), 0..30),
    ) {
        let stream: Vec<u8> = blobs.iter().flat_map(|bytes| Blob::encode_frame(bytes)).collect();
        let mut ends: Vec<usize> = splits.iter().map(|split| split.index(stream.len() + 1)).collect();
        ends.push(stream.len());
        ends.sort_unstable();

        let mut decoded = Vec::new();
        let mut buf = BytesMut::new();
        let mut start = 0;
        for end in ends {
            buf.extend_from_slice(&stream[start..end]);
            start = end;
            while let Some(blob) = Blob::decode_frame(&mut buf).map_err(fail)? {
                decoded.push(blob);
            }
        }

        prop_assert!(buf.is_empty(), "{} bytes left over", buf.len());
        let expected: Vec<Blob> = blobs.into_iter().map(|bytes| Blob { blob_id: BlobId::new(&bytes), bytes }).collect();
        prop_assert_eq!(decoded, expected);
    }
}
