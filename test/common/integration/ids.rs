//! The UUID-based ID types: made from a time, shown as text, their nil defaults, and reading a `UserId` from text.

use common::{
    auth::role::{ROLE_ADMIN_ID, ROLE_DEVELOPER_ID, RoleId},
    db::{branch::BranchId, file::FileId, lock::LockId, lockrule::LockRuleId, user::UserId},
};
use proptest::prelude::*;
use uuid::{Uuid, Version};

/// An ID type's `new(time)`, giving a plain `Uuid`.
type NewId = fn(&jiff::Timestamp) -> Uuid;

/// Each type's name and `new`. Types without a public field are read back through `Display`.
const NEW_IDS: [(&str, NewId); 6] = [
    ("BranchId", |time| BranchId::new(time).0),
    ("FileId", |time| FileId::new(time).0),
    ("LockId", |time| LockId::new(time).0),
    ("LockRuleId", |time| LockRuleId::new(time).0),
    ("RoleId", |time| Uuid::parse_str(&RoleId::new(time).to_string()).unwrap()),
    ("UserId", |time| UserId::new(time).0),
];

fn time(text: &str) -> jiff::Timestamp {
    text.parse().unwrap()
}

/// The time a UUID carries, in milliseconds since 1970.
fn uuid_millis(uuid: &Uuid) -> u64 {
    let (seconds, nanoseconds) = uuid.get_timestamp().unwrap().to_unix();
    seconds * 1000 + u64::from(nanoseconds) / 1_000_000
}

#[test]
fn new_ids_are_v7_uuids_carrying_the_time_to_the_millisecond() {
    let time = time("2026-12-08T10:11:12.123456789Z");
    for (name, new) in NEW_IDS {
        let uuid = new(&time);
        assert_eq!(uuid.get_version(), Some(Version::SortRand), "{name}");
        assert_eq!(uuid.get_timestamp().unwrap().to_unix(), (1_796_724_672, 123_000_000), "{name}");
    }
}

#[test]
fn ids_made_at_the_same_time_differ() {
    let time = time("2026-12-08T10:11:12Z");
    for (name, new) in NEW_IDS {
        assert_ne!(new(&time), new(&time), "{name}");
    }
}

#[test]
fn an_id_made_a_millisecond_later_sorts_after() {
    let earlier = time("2026-12-08T10:11:12.123999999Z");
    let later = time("2026-12-08T10:11:12.124Z");
    for (name, new) in NEW_IDS {
        assert!(new(&earlier) < new(&later), "{name}");
    }
}

/// A UUIDv7 can't carry a time before 1970, so one made from such a time carries 1970's first millisecond and sorts
/// before IDs made since. Each type's `new` used to cast the negative seconds to `u64`, which wrapped them to a time
/// past the year 10000, after every other ID.
#[test]
fn an_id_made_before_1970_carries_1970_and_sorts_first() {
    for time in [time("1969-12-31T23:59:59.999Z"), time("1900-01-01T00:00:00Z"), jiff::Timestamp::MIN] {
        for (name, new) in NEW_IDS {
            let uuid = new(&time);
            assert_eq!(uuid.get_version(), Some(Version::SortRand), "{name} at {time}");
            assert_eq!(uuid_millis(&uuid), 0, "{name} at {time}");
            assert!(uuid < new(&jiff::Timestamp::UNIX_EPOCH.checked_add(jiff::SignedDuration::from_millis(1)).unwrap()), "{name} at {time}");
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
        for (name, new) in NEW_IDS {
            let uuid = new(&time);
            prop_assert_eq!(uuid.get_version(), Some(Version::SortRand), "{}", name);
            prop_assert_eq!(uuid_millis(&uuid), millis, "{}", name);
        }
    }

    #[test]
    fn a_user_id_reads_back_what_it_shows(seconds in 0..=253_402_300_799_i64, nanoseconds in 0..1_000_000_000_i32) {
        let id = UserId::new(&jiff::Timestamp::new(seconds, nanoseconds).unwrap());
        prop_assert_eq!(id.to_string().parse::<UserId>().unwrap(), id);
    }
}

#[test]
fn ids_show_as_hyphenated_lowercase_uuids() {
    let uuid = Uuid::parse_str("01A25522-C67B-7474-9F0C-95B76FA1D863").unwrap();
    let shown = "01a25522-c67b-7474-9f0c-95b76fa1d863";
    assert_eq!(UserId(uuid).to_string(), shown);
    assert_eq!(BranchId(uuid).to_string(), shown);
    assert_eq!(LockRuleId(uuid).to_string(), shown);
}

#[test]
fn defaults_are_the_nil_uuid() {
    assert_eq!(UserId::default().0, Uuid::nil());
    assert_eq!(<UserId as Default>::default(), UserId::default());
    assert_eq!(BranchId::default().0, Uuid::nil());
    assert_eq!(FileId::default().0, Uuid::nil());
    #[cfg(feature = "non-wasm")]
    assert_eq!(common::workspace::workspace::WorkspaceId::default().0, Uuid::nil());
    assert_eq!(RoleId::default().to_string(), Uuid::nil().to_string());
}

#[test]
fn the_admin_role_has_the_nil_id_and_the_developer_role_the_next() {
    assert_eq!(ROLE_ADMIN_ID, RoleId::default());
    assert_eq!(ROLE_DEVELOPER_ID.to_string(), "00000000-0000-0000-0000-000000000001");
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

// Reading one used to panic.
#[rstest::rstest]
#[case::empty("")]
#[case::not_a_uuid("not a uuid")]
#[case::too_short("01a25522-c67b-7474-9f0c-95b76fa1d86")]
#[case::too_long("01a25522-c67b-7474-9f0c-95b76fa1d8630")]
#[case::not_hexadecimal("01a25522-c67b-7474-9f0c-95b76fa1d86g")]
#[case::surrounded_by_spaces(" 01a25522-c67b-7474-9f0c-95b76fa1d863 ")]
fn a_user_id_is_not_read_from_text_that_is_not_a_uuid(#[case] text: &str) {
    assert!(text.parse::<UserId>().is_err());
}
