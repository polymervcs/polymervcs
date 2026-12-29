//! Helpers shared by `common`'s tests: the unit tests in `test/common/unit/` and the integration tests in
//! `test/common/integration/`. `common/src/lib.rs` includes this folder as `common::testing` with a `#[path]`.
//!
//! Compiled only for tests (`cfg(test)`) or with the `test-util` feature. `common`'s own dev-dependency on itself
//! turns that feature on whenever its tests are built, so integration tests can `use common::testing` without an extra
//! flag. Release builds never include this module.
//!
//! This module is part of the library, not of a test target, so it can't use `common`'s dev-dependencies. A test
//! library it needs must also be an optional normal dependency that `test-util` turns on.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::string_slice,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::print_stdout,
    reason = "test code, where a panic is a failed test"
)]

#[cfg(feature = "non-wasm")]
pub mod faketool;
#[cfg(feature = "keyring")]
pub mod home;
#[cfg(feature = "non-wasm")]
pub mod migrations;
#[cfg(feature = "non-wasm")]
pub mod oracle;
#[cfg(feature = "non-wasm")]
pub mod repo;
#[cfg(feature = "non-wasm")]
pub mod sync;
#[cfg(feature = "non-wasm")]
pub mod workspace;

#[cfg(feature = "non-wasm")]
pub use faketool::FakeTool;
#[cfg(feature = "keyring")]
pub use home::TestHome;
#[cfg(feature = "non-wasm")]
pub use repo::{TEST_WORKSPACE_ID, TestRepo, Tree, TreeEntry};
#[cfg(feature = "non-wasm")]
pub use workspace::{TestWorkspace, in_memory_workspace_db};

/// The [`RepoPath`](crate::paths::RepoPath) that `slash` names, with `/` between its names (`""` for the root), so a
/// test can write a path as text.
#[must_use]
pub fn rp(slash: &str) -> crate::paths::RepoPath {
    crate::paths::RepoPath::from_slash(slash)
}

/// Collects `items` into a sorted `Vec`.
///
/// Many results come out of a `HashMap` or `HashSet`, whose iteration order changes from run to run. Sort them with
/// this before comparing them with an expected list.
pub fn sorted<T: Ord>(items: impl IntoIterator<Item = T>) -> Vec<T> {
    let mut items: Vec<T> = items.into_iter().collect();
    items.sort();
    items
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::sorted;

    #[test]
    fn sorted_orders_items_from_a_hash_set() {
        let items: HashSet<&str> = ["c", "a", "b"].into_iter().collect();
        assert_eq!(sorted(items), vec!["a", "b", "c"]);
    }

    #[test]
    fn sorted_keeps_duplicates() {
        assert_eq!(sorted([2, 1, 2]), vec![1, 2, 2]);
    }

    #[test]
    fn sorted_of_nothing_is_empty() {
        assert_eq!(sorted(Vec::<u8>::new()), Vec::<u8>::new());
    }
}
