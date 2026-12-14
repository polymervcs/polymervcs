//! `RepoPath`, a path as the names it's made of: how it's written with `/`, the folders it's in, and how it compares,
//! sorts and serializes.

use proptest::prelude::*;
use rstest::rstest;

use super::*;
use crate::testing::rp;

fn names(names: &[&str]) -> Vec<String> {
    names.iter().map(|name| name.to_string()).collect()
}

mod slash_form {
    use super::*;

    #[rstest]
    #[case::the_root("", &[])]
    #[case::one_name("a.txt", &["a.txt"])]
    #[case::nested("a/b/c.txt", &["a", "b", "c.txt"])]
    // Only `/` separates names: elsewhere than Windows, `\` can be part of one
    #[case::a_backslash_is_part_of_a_name("a\\b/c", &["a\\b", "c"])]
    fn splits_at_each_slash(#[case] slash: &str, #[case] expected: &[&str]) {
        assert_eq!(RepoPath::from_slash(slash).names(), names(expected));
    }

    proptest! {
        // Names without a `/`, so every path has one slash form
        #[test]
        fn round_trips(path in prop::collection::vec("[ab.\\\\ ]{1,4}", 0..5)) {
            let path = RepoPath::new(path);
            prop_assert_eq!(RepoPath::from_slash(&path.to_slash()), path.clone());
            prop_assert!(path == *path.to_slash());
        }
    }

    #[test]
    fn display_and_debug_show_it() {
        assert_eq!(rp("a/b.txt").to_string(), "a/b.txt");
        assert_eq!(format!("{:?}", rp("a/b.txt")), "\"a/b.txt\"");
        assert_eq!(rp("").to_string(), "");
    }

    #[rstest]
    #[case::the_same("a/b", "a/b", true)]
    #[case::the_root("", "", true)]
    #[case::the_root_isnt_a_name("", "a", false)]
    #[case::a_name_isnt_the_root("a", "", false)]
    #[case::an_extra_name("a/b", "a/b/c", false)]
    #[case::a_name_fewer("a/b/c", "a/b", false)]
    #[case::an_empty_last_name("a/b", "a/b/", false)]
    #[case::different_names("a/b", "a/c", false)]
    fn equals_its_slash_form(#[case] path: &str, #[case] slash: &str, #[case] expected: bool) {
        assert_eq!(rp(path) == slash, expected);
        assert_eq!(slash == rp(path), expected);
    }

    #[test]
    fn a_list_of_paths_equals_a_list_of_slash_forms() {
        assert_eq!(vec![rp("a"), rp("a/b")], ["a", "a/b"]);
    }
}

mod parts {
    use super::*;

    #[test]
    fn the_root_has_no_names() {
        assert!(RepoPath::root().is_root());
        assert_eq!(RepoPath::root(), rp(""));
        assert_eq!(RepoPath::root().name(), None);
        assert_eq!(RepoPath::root().parent(), None);
    }

    #[test]
    fn name_and_parent() {
        let path = rp("a/b/c.txt");
        assert_eq!(path.name(), Some("c.txt"));
        assert_eq!(path.parent(), Some(rp("a/b").names()));
        assert_eq!(rp("c.txt").parent(), Some(RepoPath::root().names()));
    }

    #[test]
    fn join_and_with_name() {
        assert_eq!(rp("a").join("b.txt"), "a/b.txt");
        assert_eq!(RepoPath::root().join("b.txt"), "b.txt");
        assert_eq!(rp("a/b.txt").with_name("c.txt"), "a/c.txt");
        assert_eq!(rp("b.txt").with_name("c.txt"), "c.txt");
        assert_eq!(RepoPath::root().with_name("c.txt"), RepoPath::root());
    }

    #[test]
    fn parent_paths_are_innermost_first() {
        assert_eq!(rp("a/b/c").parent_paths().collect::<Vec<_>>(), [rp("a/b").names(), rp("a").names()]);
        assert_eq!(rp("a").parent_paths().count(), 0);
        assert_eq!(rp("").parent_paths().count(), 0);
    }

    #[test]
    fn parent_paths_only_split_between_names() {
        assert_eq!(rp("a\\b/c").parent_paths().collect::<Vec<_>>(), [rp("a\\b").names()]);
    }
}

mod folders {
    use super::*;

    #[rstest]
    #[case::the_folder_itself("a", "a", true)]
    #[case::a_file_in_it("a/b.txt", "a", true)]
    #[case::deeper("a/b/c.txt", "a", true)]
    #[case::the_root_holds_everything("a/b.txt", "", true)]
    #[case::the_root_itself("", "", true)]
    #[case::a_name_starting_with_it("a2", "a", false)]
    #[case::in_a_folder_starting_with_it("a2/b.txt", "a", false)]
    #[case::a_folder_it_is_in("a", "a/b", false)]
    #[case::a_sibling("a/c", "a/b", false)]
    // Only `/` separates names: elsewhere than Windows, `\` can be part of one
    #[case::a_name_starting_with_it_and_a_backslash("a\\b.txt", "a", false)]
    #[case::in_it_with_a_backslash_in_the_name("a/b\\c.txt", "a", true)]
    #[case::a_sibling_starting_with_it_and_a_backslash("a/b\\c.txt", "a/b", false)]
    fn is_at_or_under_checks_whole_names(#[case] path: &str, #[case] folder: &str, #[case] expected: bool) {
        assert_eq!(rp(path).is_at_or_under(&rp(folder)), expected);
        // Under leaves out the folder itself
        assert_eq!(rp(path).is_under(&rp(folder)), expected && path != folder);
    }

    #[rstest]
    #[case::the_folder_itself("a", "a", "z", "z")]
    #[case::a_file_in_it("a/b.txt", "a", "z", "z/b.txt")]
    #[case::deeper("a/b/c.txt", "a/b", "z", "z/c.txt")]
    #[case::into_another_folder("a/b.txt", "a", "x/y", "x/y/b.txt")]
    #[case::out_of_the_root("b.txt", "", "x", "x/b.txt")]
    fn moved_replaces_the_folder(#[case] path: &str, #[case] from: &str, #[case] to: &str, #[case] expected: &str) {
        assert_eq!(rp(path).moved(&rp(from), &rp(to)), expected);
    }
}

/// A folder comes right before what's in it, whatever names start the same as it: the order of the names, not of the
/// slash forms, where `.` and ` ` come before `/`.
#[test]
fn sorts_in_tree_order() {
    let mut paths = vec![rp("a.txt"), rp("a/b"), rp("a b"), rp("a"), rp("")];
    paths.sort();
    assert_eq!(paths, ["", "a", "a/b", "a b", "a.txt"]);
}

/// Serialized as its names, so sending a path never relies on its names holding no `/`.
#[test]
fn serializes_as_its_names() {
    assert_eq!(serde_json::to_string(&rp("a/b.txt")).unwrap(), r#"["a","b.txt"]"#);
    assert_eq!(serde_json::to_string(&RepoPath::root()).unwrap(), "[]");
    assert_eq!(serde_json::from_str::<RepoPath>(r#"["a","b.txt"]"#).unwrap(), "a/b.txt");
}

/// A `HashMap` or `HashSet` of paths can be looked up by names.
#[test]
fn looks_up_by_names() {
    let paths = std::collections::HashSet::from([rp("a/b.txt")]);
    assert!(paths.contains(rp("a/b.txt").names()));
    assert!(!paths.contains(rp("a").names()));
}

#[cfg(feature = "non-wasm")]
mod relative_paths {
    use std::path::Path;

    use super::*;

    #[test]
    fn takes_each_name() {
        assert_eq!(RepoPath::from_relative(Path::new("a/b.txt")).unwrap(), "a/b.txt");
        assert_eq!(RepoPath::from_relative(Path::new("")).unwrap(), RepoPath::root());
    }

    #[rstest]
    #[case::a_parent("../a.txt")]
    #[case::a_parent_further_in("a/../b.txt")]
    #[case::an_absolute_path(if cfg!(windows) { "C:\\a.txt" } else { "/a.txt" })]
    fn refuses_what_isnt_a_name(#[case] path: &str) {
        assert!(RepoPath::from_relative(Path::new(path)).is_err());
    }
}
