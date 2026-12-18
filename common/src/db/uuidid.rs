//! The ID types that are a UUID, all declared by [`uuid_id!`].

/// A UUIDv7 carrying `time` to the millisecond, for the ID types made from a time. A UUIDv7 can't carry a time before
/// 1970, so those carry 1970's first millisecond.
pub(crate) fn uuid_v7(time: &jiff::Timestamp) -> uuid::Uuid {
    let since_1970 = std::time::Duration::try_from(time.as_duration()).unwrap_or_default();
    uuid::Uuid::new_v7(uuid::Timestamp::from_unix(uuid::NoContext, since_1970.as_secs(), since_1970.subsec_nanos()))
}

/// Declares an ID type that's a UUID: `Copy`, compared and hashed by its UUID, serialized and stored as it, shown and
/// read as hyphenated text (`FromStr` takes either case), and made from a time with `new` (a UUIDv7, see
/// [`uuid_v7`]). Attributes given before the struct (doc comments, more derives such as `Default`) are kept.
///
/// ```text
/// uuid_id! {
///     /// A thing.
///     pub struct ThingId(pub Uuid);
/// }
/// ```
macro_rules! uuid_id {
    ($(#[$attribute:meta])* $visibility:vis struct $name:ident($field_visibility:vis Uuid);) => {
        $(#[$attribute])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize, toasty::Embed)]
        $visibility struct $name($field_visibility uuid::Uuid);

        impl $name {
            /// A new ID, a UUIDv7 carrying `time` to the millisecond.
            pub fn new(time: &jiff::Timestamp) -> Self {
                Self($crate::db::uuidid::uuid_v7(time))
            }
        }

        impl std::fmt::Display for $name {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str(&self.0.to_string())
            }
        }

        impl std::str::FromStr for $name {
            type Err = uuid::Error;

            fn from_str(text: &str) -> Result<Self, Self::Err> {
                uuid::Uuid::from_str(text).map(Self)
            }
        }
    };
}

pub(crate) use uuid_id;
