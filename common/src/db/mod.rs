pub mod blob;
pub mod blobsize;
pub mod branch;
pub mod commit;
pub mod commitchange;
pub mod committedfile;
pub mod diff;
pub mod file;
pub mod lock;
pub mod lockrule;
#[cfg(feature = "non-wasm")]
pub mod lockrulematcher;
pub mod repository;
pub mod user;

pub mod manytomany;
pub mod onetomany;
pub mod op;

/// A UUIDv7 carrying `time` to the millisecond, for the ID types made from a time. A UUIDv7 can't carry a time before
/// 1970, so those carry 1970's first millisecond.
pub(crate) fn uuid_v7(time: &jiff::Timestamp) -> uuid::Uuid {
    let since_1970 = std::time::Duration::try_from(time.as_duration()).unwrap_or_default();
    uuid::Uuid::new_v7(uuid::Timestamp::from_unix(uuid::NoContext, since_1970.as_secs(), since_1970.subsec_nanos()))
}
