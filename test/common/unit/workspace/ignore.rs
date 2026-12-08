use proptest::prelude::*;

use super::*;
use crate::db::filepath::FilePath;

proptest! {
    // `FilePath::parent_paths` also splits at "\", but on paths with only "/" the two agree
    #[test]
    fn parent_paths_agree_with_file_path_on_slash_paths(path in "[ab./]{0,16}") {
        prop_assert_eq!(parent_paths(&path).collect::<Vec<_>>(), FilePath::parent_paths(&path).collect::<Vec<_>>());
    }
}

#[test]
fn parent_paths_are_innermost_first() {
    assert_eq!(parent_paths("a/b/c").collect::<Vec<_>>(), ["a/b", "a"]);
    assert_eq!(parent_paths("a").count(), 0);
    assert_eq!(parent_paths("").count(), 0);
}

// `normalize` turns "\" into "/" first on Windows, where it's a separator. Elsewhere it's part of a name.
#[test]
fn parent_paths_only_split_at_slashes() {
    assert_eq!(parent_paths("a\\b/c").collect::<Vec<_>>(), ["a\\b"]);
}

#[test]
fn normalize_turns_backslashes_into_slashes_only_on_windows() {
    let expected = if cfg!(windows) { "a/b/c" } else { "a\\b/c" };
    assert_eq!(normalize("a\\b/c"), expected);
}
