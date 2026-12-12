//! Helpers that work on paths in the repository as strings: the folders a path is in, where a path was before a
//! commit's renames, and which folder's ignore rules a `.pvcsignore` path sets.

use std::collections::HashSet;

use common::db::{
    diff::{Rename, TreeChanges},
    filepath::FilePath,
};
use proptest::prelude::*;
use rstest::rstest;

fn parents(path: &str) -> Vec<&str> {
    FilePath::parent_paths(path).collect()
}

fn rename(new_path: &str, old_path: &str) -> Rename {
    Rename { new_path: new_path.to_string(), old_path: old_path.to_string() }
}

#[rstest]
#[case::root("", &[])]
#[case::at_the_root("a", &[])]
#[case::one_folder_deep("a/b", &["a"])]
#[case::innermost_first("a/b/c", &["a/b", "a"])]
// Only `/` separates names: elsewhere than Windows, `\` can be part of one
#[case::backslashes("a\\b\\c", &[])]
#[case::backslashes_and_slashes("a\\b/c\\d/e", &["a\\b/c\\d", "a\\b"])]
#[case::dots_are_names("./a/../b", &["./a/..", "./a", "."])]
// Paths in a commit have neither of these, but the results are what a caller would get
#[case::trailing_slash_counts_as_an_empty_name("a/b/", &["a/b", "a"])]
#[case::leading_slash_gives_the_root_as_an_empty_folder("/a/b", &["/a", ""])]
#[case::double_slash_gives_a_folder_ending_in_slash("a//b", &["a/", "a"])]
fn parent_paths_lists_the_folders_a_path_is_in(#[case] path: &str, #[case] expected: &[&str]) {
    assert_eq!(parents(path), expected);
}

proptest! {
    /// Each folder is the path up to one of its slashes, innermost first, so there's one per slash.
    #[test]
    fn parent_paths_cut_the_path_at_each_slash(path in "[ab./\\\\]{0,16}") {
        let expected = path.rmatch_indices('/').map(|(i, _)| &path[..i]).collect::<Vec<_>>();
        prop_assert_eq!(parents(&path), expected);
    }
}

/// The changes of a commit that renamed `a.txt` to `b.txt`, renamed and changed `c.txt` as `c2.txt`, renamed the
/// folder `old` to `new`, and inside it renamed the folder `inner` to `inner2` and the file `f.txt` to `g.txt`.
fn renaming_changes() -> TreeChanges {
    TreeChanges {
        changed: vec!["new/changed.txt".to_string()],
        added: vec!["added.txt".to_string()],
        deleted: vec!["deleted.txt".to_string()],
        renamed: vec![
            rename("b.txt", "a.txt"),
            rename("new", "old"),
            rename("new/g.txt", "old/f.txt"),
            rename("new/inner2", "old/inner"),
        ],
        renamed_and_changed: vec![rename("c2.txt", "c.txt")],
        dir_paths: HashSet::from(["new".to_string(), "new/inner2".to_string()]),
    }
}

#[rstest]
#[case::renamed_file("b.txt", "a.txt")]
#[case::renamed_and_changed_file("c2.txt", "c.txt")]
#[case::renamed_folder("new", "old")]
#[case::in_a_renamed_folder("new/x.txt", "old/x.txt")]
#[case::deeper_in_a_renamed_folder("new/sub/y.txt", "old/sub/y.txt")]
#[case::changed_in_a_renamed_folder("new/changed.txt", "old/changed.txt")]
#[case::renamed_file_in_a_renamed_folder("new/g.txt", "old/f.txt")]
#[case::renamed_folder_in_a_renamed_folder("new/inner2", "old/inner")]
#[case::in_a_renamed_folder_in_a_renamed_folder("new/inner2/z.txt", "old/inner/z.txt")]
#[case::not_renamed("keep.txt", "keep.txt")]
#[case::added("added.txt", "added.txt")]
#[case::name_starting_with_a_renamed_folder("new2/x.txt", "new2/x.txt")]
#[case::name_starting_with_a_renamed_file("b.txt2", "b.txt2")]
#[case::old_name_of_a_renamed_folder("old/x.txt", "old/x.txt")]
#[case::a_name_starting_like_a_renamed_folder_and_a_backslash("new\\x.txt", "new\\x.txt")]
fn old_path_follows_renames_of_the_path_and_its_folders(#[case] path: &str, #[case] expected: &str) {
    assert_eq!(renaming_changes().old_path(path), expected);
}

#[test]
fn old_path_with_no_changes_is_the_path() {
    assert_eq!(TreeChanges::default().old_path("a/b.txt"), "a/b.txt");
}

#[rstest]
#[case::changed(TreeChanges { changed: vec!["a".to_string()], ..TreeChanges::default() })]
#[case::added(TreeChanges { added: vec!["a".to_string()], ..TreeChanges::default() })]
#[case::deleted(TreeChanges { deleted: vec!["a".to_string()], ..TreeChanges::default() })]
#[case::renamed(TreeChanges { renamed: vec![rename("b", "a")], ..TreeChanges::default() })]
#[case::renamed_and_changed(TreeChanges { renamed_and_changed: vec![rename("b", "a")], ..TreeChanges::default() })]
fn changes_with_any_entry_are_not_empty(#[case] changes: TreeChanges) {
    assert!(!changes.is_empty());
}

#[test]
fn changes_with_nothing_listed_are_empty() {
    assert!(TreeChanges::default().is_empty());
}

/// `dir_paths` only says which of the listed paths are folders, so it doesn't count as a change by itself.
#[test]
fn changes_with_only_folder_paths_are_empty() {
    let changes = TreeChanges { dir_paths: HashSet::from(["a".to_string()]), ..TreeChanges::default() };
    assert!(changes.is_empty());
}

#[cfg(feature = "non-wasm")]
mod non_wasm {
    use common::{
        db::{
            diff::find_changes,
            filepath::FilePath,
        },
        testing::{TestRepo, Tree, TreeEntry},
        workspace::{manytomany::pendingfile::PendingFile, op::refreshignored::ignore_rules_folder},
    };
    use proptest::prelude::*;
    use rstest::rstest;

    use super::rename;

    proptest! {
        /// `PendingFile` has its own name for the same function.
        #[test]
        fn pending_file_parent_paths_are_file_path_parent_paths(path in "[ab./\\\\]{0,16}") {
            prop_assert_eq!(
                PendingFile::parent_paths(&path).collect::<Vec<_>>(),
                FilePath::parent_paths(&path).collect::<Vec<_>>(),
            );
        }
    }

    /// `old_path` on the changes `find_changes` finds, rather than ones written by hand: every path in the new tree
    /// leads back to the same entry in the old one, apart from the file that was renamed and changed.
    #[tokio::test]
    async fn old_path_finds_each_entry_of_the_new_tree_in_the_old_one() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        let before = Tree::new()
            .file("keep.txt", "keep")
            .file("a.txt", "a")
            .file("c.txt", "c")
            .file("old/x.txt", "x")
            .file("old/f.txt", "f")
            .file("old/sub/y.txt", "y")
            .file("old/inner/z.txt", "z");
        let after = Tree::new()
            .file("keep.txt", "keep")
            .file("b.txt", "a")
            .file("c2.txt", "c changed")
            .file("new/x.txt", "x")
            .file("new/g.txt", "f")
            .file("new/sub/y.txt", "y")
            .file("new/inner2/z.txt", "z");
        let renames = [
            rename("b.txt", "a.txt"),
            rename("c2.txt", "c.txt"),
            rename("new", "old"),
            rename("new/g.txt", "old/f.txt"),
            rename("new/inner2", "old/inner"),
        ];
        let c1 = repo.commit(main, &before).await?;
        let c2 = repo.commit(main, &after).await?;
        let (root1, root2) = (repo.root_file_id(c1).await?, repo.root_file_id(c2).await?);

        let changes = find_changes(&mut repo.db, Some(root1), Some(root2), &renames).await?;

        // Every rename was taken, so none was left as an add and a delete
        let mut found = changes.renamed.iter().chain(&changes.renamed_and_changed).cloned().collect::<Vec<_>>();
        found.sort();
        let mut expected = renames.to_vec();
        expected.sort();
        assert_eq!(found, expected);
        assert_eq!(changes.renamed_and_changed, [rename("c2.txt", "c.txt")]);
        assert!(changes.added.is_empty() && changes.deleted.is_empty() && changes.changed.is_empty(), "{changes:?}");

        for (path, entry) in after.entries() {
            let old_path = changes.old_path(path);
            let old_entry = before.get(&old_path).unwrap_or_else(|| panic!("{path}'s old path {old_path} isn't in the old tree"));
            match path.as_str() {
                "c2.txt" => assert!(matches!(old_entry, TreeEntry::File(_)), "{path} was {old_entry:?}"),
                _ => assert_eq!(old_entry, entry, "{path} was {old_path}"),
            }
        }
        Ok(())
    }

    #[rstest]
    #[case::at_the_root(".pvcsignore", Some(""))]
    #[case::in_a_folder("a/.pvcsignore", Some("a"))]
    #[case::deeper("a/b/.pvcsignore", Some("a/b"))]
    #[case::other_case(".PVCSIGNORE", Some(""))]
    #[case::other_case_in_a_folder("a/.PvcsIgnore", Some("a"))]
    #[case::root("", None)]
    #[case::other_file("a/b.txt", None)]
    #[case::longer_name("a/.pvcsignore.bak", None)]
    #[case::name_ending_in_it("a/x.pvcsignore", None)]
    #[case::inside_a_folder_named_like_it(".pvcsignore/a", None)]
    #[case::trailing_slash("a/.pvcsignore/", None)]
    // Only `/` separates names: elsewhere than Windows, `\` can be part of one
    #[case::a_name_ending_in_it_after_a_backslash("a\\b\\.pvcsignore", None)]
    fn ignore_rules_folder_is_where_a_pvcsignore_is(#[case] path: &str, #[case] expected: Option<&str>) {
        assert_eq!(ignore_rules_folder(path).as_deref(), expected);
    }
}
