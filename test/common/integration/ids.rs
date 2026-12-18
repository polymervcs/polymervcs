//! The UUID-based ID types: made from a time, shown and read as text, serialized as their UUID, their nil defaults and
//! named constants.

use std::{fmt::{Debug, Display}, hash::Hash, str::FromStr};

use common::{
    auth::{role::RoleId, session::SessionId},
    db::{branch::BranchId, file::FileId, lock::LockId, lockrule::LockRuleId, repository::RepositoryId, user::UserId},
};
#[cfg(feature = "non-wasm")]
use common::workspace::workspace::WorkspaceId;
use proptest::prelude::*;
use serde::{Serialize, de::DeserializeOwned};
use uuid::{Uuid, Version};

/// What every UUID ID type has, so each check below runs on all of them.
trait IdType: Copy + Eq + Hash + Debug + Display + FromStr<Err = uuid::Error> + Serialize + DeserializeOwned {
    fn new(time: &jiff::Timestamp) -> Self;
}

/// One type's checks as plain functions, so one table holds every type.
struct Checks {
    /// `new`, giving the plain `Uuid`.
    new: fn(&jiff::Timestamp) -> Uuid,
    /// Reads the text as an ID and shows it again, or gives the error.
    reshown: fn(&str) -> Result<String, uuid::Error>,
    /// Whether an ID made at the time reads back what it shows, as the same ID.
    reads_back: fn(&jiff::Timestamp) -> bool,
    /// Whether an ID made at the time is copied, compared and hashed by its UUID.
    copied_compared_and_hashed: fn(&jiff::Timestamp) -> bool,
    /// An ID made at the time, as JSON and as CBOR, with its UUID serialized the same ways; and whether both read back
    /// as the ID.
    serialized: fn(&jiff::Timestamp) -> Serialized,
}

#[derive(Debug, PartialEq)]
struct Serialized {
    json: serde_json::Value,
    cbor: Vec<u8>,
    reads_back: bool,
}

impl Checks {
    const fn of<T: IdType>() -> Checks {
        Checks {
            new: |time| uuid_of(T::new(time)),
            reshown: |text| text.parse::<T>().map(|id| id.to_string()),
            reads_back: |time| {
                let id = T::new(time);
                id.to_string().parse::<T>().is_ok_and(|read| read == id)
            },
            copied_compared_and_hashed: |time| {
                let id = T::new(time);
                let copy = id;
                let other = T::new(time);
                let hasher = std::hash::RandomState::new();
                let hash = |id: &T| std::hash::BuildHasher::hash_one(&hasher, id);
                copy == id && other != id && hash(&copy) == hash(&id) && hash(&other) != hash(&id)
            },
            serialized: |time| {
                let id = T::new(time);
                let json = serde_json::to_value(id).unwrap();
                let mut cbor = Vec::new();
                ciborium::into_writer(&id, &mut cbor).unwrap();
                let reads_back = serde_json::from_value::<T>(json.clone()).unwrap() == id
                    && ciborium::from_reader::<T, _>(cbor.as_slice()).unwrap() == id;
                Serialized { json, cbor, reads_back }
            },
        }
    }
}

macro_rules! id_types {
    ($($(#[$attribute:meta])* $name:ident),* $(,)?) => {
        $($(#[$attribute])* impl IdType for $name {
            fn new(time: &jiff::Timestamp) -> Self {
                $name::new(time)
            }
        })*

        /// Each type's name and checks.
        const ID_TYPES: &[(&str, Checks)] = &[$($(#[$attribute])* (stringify!($name), Checks::of::<$name>())),*];
    };
}

id_types!(
    BranchId,
    FileId,
    LockId,
    LockRuleId,
    RepositoryId,
    RoleId,
    SessionId,
    UserId,
    #[cfg(feature = "non-wasm")]
    WorkspaceId,
);

/// The UUID an ID holds, read back through `Display`, since some types have no public field.
fn uuid_of<T: IdType>(id: T) -> Uuid {
    Uuid::parse_str(&id.to_string()).unwrap()
}

fn time(text: &str) -> jiff::Timestamp {
    text.parse().unwrap()
}

/// The time a UUID carries, in milliseconds since 1970.
fn uuid_millis(uuid: &Uuid) -> u64 {
    let (seconds, nanoseconds) = uuid.get_timestamp().unwrap().to_unix();
    seconds * 1000 + u64::from(nanoseconds) / 1_000_000
}

#[test]
fn every_id_type_is_checked() {
    let expected = if cfg!(feature = "non-wasm") { 9 } else { 8 };
    assert_eq!(ID_TYPES.len(), expected);
}

mod made_from_a_time {
    use super::*;

    #[test]
    fn new_ids_are_v7_uuids_carrying_the_time_to_the_millisecond() {
        let time = time("2026-12-08T10:11:12.123456789Z");
        for (name, checks) in ID_TYPES {
            let uuid = (checks.new)(&time);
            assert_eq!(uuid.get_version(), Some(Version::SortRand), "{name}");
            assert_eq!(uuid.get_timestamp().unwrap().to_unix(), (1_796_724_672, 123_000_000), "{name}");
        }
    }

    #[test]
    fn ids_made_at_the_same_time_differ() {
        let time = time("2026-12-08T10:11:12Z");
        for (name, checks) in ID_TYPES {
            assert_ne!((checks.new)(&time), (checks.new)(&time), "{name}");
        }
    }

    #[test]
    fn an_id_made_a_millisecond_later_sorts_after() {
        let earlier = time("2026-12-08T10:11:12.123999999Z");
        let later = time("2026-12-08T10:11:12.124Z");
        for (name, checks) in ID_TYPES {
            assert!((checks.new)(&earlier) < (checks.new)(&later), "{name}");
        }
    }

    /// A UUIDv7 can't carry a time before 1970, so one made from such a time carries 1970's first millisecond and
    /// sorts before IDs made since. Each type's `new` used to cast the negative seconds to `u64`, which wrapped them to
    /// a time past the year 10000, after every other ID.
    #[test]
    fn an_id_made_before_1970_carries_1970_and_sorts_first() {
        let first_millisecond = jiff::Timestamp::UNIX_EPOCH.checked_add(jiff::SignedDuration::from_millis(1)).unwrap();
        for time in [time("1969-12-31T23:59:59.999Z"), time("1900-01-01T00:00:00Z"), jiff::Timestamp::MIN] {
            for (name, checks) in ID_TYPES {
                let uuid = (checks.new)(&time);
                assert_eq!(uuid.get_version(), Some(Version::SortRand), "{name} at {time}");
                assert_eq!(uuid_millis(&uuid), 0, "{name} at {time}");
                assert!(uuid < (checks.new)(&first_millisecond), "{name} at {time}");
            }
        }
    }

    proptest! {
        #[test]
        fn new_ids_carry_any_time_since_1970(
            // From 1970 to jiff's last second, the end of 9999.
            seconds in 0..=253_402_300_799_i64,
            nanoseconds in 0..1_000_000_000_i32,
        ) {
            let time = jiff::Timestamp::new(seconds, nanoseconds).unwrap();
            let millis = u64::try_from(time.as_millisecond()).unwrap();
            for (name, checks) in ID_TYPES {
                let uuid = (checks.new)(&time);
                prop_assert_eq!(uuid.get_version(), Some(Version::SortRand), "{}", name);
                prop_assert_eq!(uuid_millis(&uuid), millis, "{}", name);
            }
        }
    }
}

mod as_values {
    use super::*;

    #[test]
    fn ids_are_copied_compared_and_hashed_by_their_uuid() {
        let time = time("2026-12-08T10:11:12Z");
        for (name, checks) in ID_TYPES {
            assert!((checks.copied_compared_and_hashed)(&time), "{name}");
        }
    }

    /// Serialized as their UUID, so the wire format and the databases' columns are a plain UUID's.
    #[test]
    fn ids_serialize_as_their_uuid() {
        let time = time("2026-12-08T10:11:12Z");
        for (name, checks) in ID_TYPES {
            let serialized = (checks.serialized)(&time);
            let uuid = uuid_of_json(&serialized.json);
            let mut uuid_cbor = Vec::new();
            ciborium::into_writer(&uuid, &mut uuid_cbor).unwrap();
            assert_eq!(serialized.json, serde_json::to_value(uuid).unwrap(), "{name}");
            assert_eq!(serialized.cbor, uuid_cbor, "{name}");
            assert!(serialized.reads_back, "{name}");
        }
    }

    fn uuid_of_json(json: &serde_json::Value) -> Uuid {
        Uuid::parse_str(json.as_str().expect("a UUID shown as text")).unwrap()
    }
}

mod as_text {
    use super::*;

    #[test]
    fn ids_show_as_hyphenated_lowercase_uuids() {
        for (name, checks) in ID_TYPES {
            let shown = (checks.reshown)("01A25522-C67B-7474-9F0C-95B76FA1D863").unwrap();
            assert_eq!(shown, "01a25522-c67b-7474-9f0c-95b76fa1d863", "{name}");
        }
    }

    #[test]
    fn a_user_id_is_read_from_a_uuid() {
        let id: UserId = "01a25522-c67b-7474-9f0c-95b76fa1d863".parse().unwrap();
        assert_eq!(id.0, Uuid::from_u128(0x01a25522_c67b_7474_9f0c_95b76fa1d863));
    }

    #[test]
    fn a_user_id_is_read_from_a_uuid_in_capitals() {
        let id: UserId = "01A25522-C67B-7474-9F0C-95B76FA1D863".parse().unwrap();
        assert_eq!(id.0, Uuid::from_u128(0x01a25522_c67b_7474_9f0c_95b76fa1d863));
    }

    // Reading a user ID used to panic.
    #[rstest::rstest]
    #[case::empty("")]
    #[case::not_a_uuid("not a uuid")]
    #[case::too_short("01a25522-c67b-7474-9f0c-95b76fa1d86")]
    #[case::too_long("01a25522-c67b-7474-9f0c-95b76fa1d8630")]
    #[case::not_hexadecimal("01a25522-c67b-7474-9f0c-95b76fa1d86g")]
    #[case::surrounded_by_spaces(" 01a25522-c67b-7474-9f0c-95b76fa1d863 ")]
    fn an_id_is_not_read_from_text_that_is_not_a_uuid(#[case] text: &str) {
        for (name, checks) in ID_TYPES {
            assert!((checks.reshown)(text).is_err(), "{name}");
        }
    }

    proptest! {
        #[test]
        fn an_id_reads_back_what_it_shows(seconds in 0..=253_402_300_799_i64, nanoseconds in 0..1_000_000_000_i32) {
            let time = jiff::Timestamp::new(seconds, nanoseconds).unwrap();
            for (name, checks) in ID_TYPES {
                prop_assert!((checks.reads_back)(&time), "{}", name);
            }
        }
    }
}

mod nil_ids {
    use super::*;

    #[test]
    fn defaults_are_the_nil_uuid() {
        assert_eq!(UserId::default().0, Uuid::nil());
        assert_eq!(BranchId::default().0, Uuid::nil());
        assert_eq!(FileId::default().0, Uuid::nil());
    }

    #[test]
    fn the_single_rows_and_the_root_folders_parent_have_the_nil_id() {
        assert_eq!(RepositoryId::ONLY.0, Uuid::nil());
        #[cfg(feature = "non-wasm")]
        assert_eq!(WorkspaceId::ONLY.0, Uuid::nil());
        assert_eq!(FileId::ROOT_PARENT.0, Uuid::nil());
        assert_eq!(UserId::NONE.0, Uuid::nil());
    }

    #[test]
    fn the_admin_role_has_the_nil_id_and_the_developer_role_the_next() {
        assert_eq!(uuid_of(RoleId::ADMIN), Uuid::nil());
        assert_eq!(RoleId::DEVELOPER.to_string(), "00000000-0000-0000-0000-000000000001");
    }
}
