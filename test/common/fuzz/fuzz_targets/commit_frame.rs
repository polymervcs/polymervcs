//! A commit frame as the server reads it from a client: any bytes, decoded from CBOR as a `CommitFrame`.
//!
//! Decoding must not panic, and a frame it accepts must be one a client could have sent: it encodes, and decodes again
//! to the same frame (compared by its encoding, as frames have no `PartialEq`). The paths in it then go through the
//! checks the server makes before it stores them, which must not panic either.
//!
//! `commit_frame.dict` holds the names the CBOR uses, which helps the fuzzer get past the first map key. Run with
//! `-- -dict=test/common/fuzz/commit_frame.dict`.

#![no_main]

use common::{clientargs::CommitFrame, paths::check_path};
use dioxus_fullstack::{CborEncoding, Encoding};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let Some(frame) = CborEncoding::decode::<CommitFrame>(bytes::Bytes::copy_from_slice(data)) else { return };
    let encoded = CborEncoding::to_bytes(&frame).expect("a decoded frame encodes");
    let again = CborEncoding::decode::<CommitFrame>(encoded.clone()).expect("an encoded frame decodes");
    assert_eq!(CborEncoding::to_bytes(&again), Some(encoded), "{frame:?} decodes to something else");

    match frame {
        CommitFrame::Meta(meta) => {
            for rename in &meta.renames {
                let _ = check_path(&rename.new_path);
                let _ = check_path(&rename.old_path);
            }
        },
        CommitFrame::File(file) => {
            let _ = check_path(&file.path);
        },
        CommitFrame::Blob(_) | CommitFrame::Ancestry(_) => {},
    }
});
