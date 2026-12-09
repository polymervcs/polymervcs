//! `find_diffs`, what has to change on disk to turn one tree into another: `switch` runs it to move a workspace to
//! another commit, and `refresh_pending` to find the paths that differ from the working commit.
//!
//! It gives the topmost paths to delete and every entry to write. The caller deletes first and then writes, so a path
//! that changes between a file and a folder is in both lists. Unchanged files and folders keep their `FileId` from the
//! parent commit, so they're skipped without being read. It knows nothing of renames: a rename is a delete and a write.
//! Neither list is in any particular order, so the tests sort them.

use std::collections::BTreeMap;

use common::{
    db::{
        blob::BlobId,
        committedfile::CommittedFile,
        diff::find_diffs,
        file::{FileEntry, FileId},
        filepath::FilePath,
    },
    testing::{TestRepo, Tree, TreeEntry},
};
use proptest::prelude::*;

/// The entry a small file's contents commit as: one blob, since it's smaller than the test blob size.
fn file_entry(contents: &str) -> FileEntry {
    FileEntry::File(vec![BlobId::new(contents.as_bytes())])
}

fn file(path: &str, contents: &str) -> (String, FileEntry) {
    (path.to_string(), file_entry(contents))
}

fn dir(path: &str) -> (String, FileEntry) {
    (path.to_string(), FileEntry::Directory)
}

fn paths(paths: &[&str]) -> Vec<String> {
    paths.iter().map(|path| path.to_string()).collect()
}

/// What `find_diffs` gave, each list sorted by path.
#[derive(Debug, Default, PartialEq)]
struct Diffs {
    delete: Vec<String>,
    write: Vec<(String, FileEntry)>,
}

impl Diffs {
    fn sorted(mut delete: Vec<String>, mut write: Vec<(String, FileEntry)>) -> Self {
        delete.sort();
        write.sort_by(|(path1, _), (path2, _)| path1.cmp(path2));
        Diffs { delete, write }
    }
}

/// Commits the trees given on `main` (`from` first) and finds the diffs between their roots, `None` being no tree.
async fn diffs_with(from: Option<&Tree>, to: Option<&Tree>) -> Result<Diffs, anyhow::Error> {
    let mut repo = TestRepo::new().await?;
    let mut root = async |tree: Option<&Tree>| -> Result<Option<FileId>, anyhow::Error> {
        let Some(tree) = tree else { return Ok(None) };
        let commit_id = repo.commit(repo.main, tree).await?;
        Ok(Some(repo.root_file_id(commit_id).await?))
    };
    let from = root(from).await?;
    let to = root(to).await?;
    let (mut delete, mut write) = (vec![], vec![]);
    find_diffs(&mut repo.db, &mut delete, &mut write, from, to).await?;
    Ok(Diffs::sorted(delete, write))
}

async fn diffs(from: &Tree, to: &Tree) -> Result<Diffs, anyhow::Error> {
    diffs_with(Some(from), Some(to)).await
}

/// Files and folders at three depths, with an empty folder.
fn first_tree() -> Tree {
    Tree::new()
        .file("a.txt", "a")
        .file("b/c.txt", "c")
        .file("b/d/e.txt", "e")
        .dir("b/empty")
}

mod unchanged {
    use super::*;

    /// Every entry kept its `FileId`, so nothing under the roots is read.
    #[tokio::test]
    async fn the_same_tree_committed_again_has_nothing_to_do() -> Result<(), anyhow::Error> {
        assert_eq!(diffs(&first_tree(), &first_tree()).await?, Diffs::default());
        Ok(())
    }

    #[tokio::test]
    async fn the_same_root_on_both_sides_has_nothing_to_do() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let c1 = repo.commit(repo.main, &first_tree()).await?;
        let root = repo.root_file_id(c1).await?;
        let (mut delete, mut write) = (vec![], vec![]);

        find_diffs(&mut repo.db, &mut delete, &mut write, Some(root), Some(root)).await?;

        assert_eq!(Diffs::sorted(delete, write), Diffs::default());
        Ok(())
    }

    #[tokio::test]
    async fn two_empty_trees_have_nothing_to_do() -> Result<(), anyhow::Error> {
        assert_eq!(diffs(&Tree::new(), &Tree::new()).await?, Diffs::default());
        Ok(())
    }
}

mod files {
    use super::*;

    #[tokio::test]
    async fn adding_a_file_writes_it() -> Result<(), anyhow::Error> {
        let diffs = diffs(&first_tree(), &first_tree().file("z.txt", "z")).await?;

        assert_eq!(diffs, Diffs { write: vec![file("z.txt", "z")], ..Diffs::default() });
        Ok(())
    }

    /// The folders it's in got new `FileId`s, but they're still folders, so they aren't written again.
    #[tokio::test]
    async fn adding_a_file_in_a_folder_writes_only_the_file() -> Result<(), anyhow::Error> {
        let diffs = diffs(&first_tree(), &first_tree().file("b/d/z.txt", "z")).await?;

        assert_eq!(diffs, Diffs { write: vec![file("b/d/z.txt", "z")], ..Diffs::default() });
        Ok(())
    }

    #[tokio::test]
    async fn changing_a_file_writes_its_new_contents() -> Result<(), anyhow::Error> {
        let diffs = diffs(&first_tree(), &first_tree().file("b/d/e.txt", "changed")).await?;

        assert_eq!(diffs, Diffs { write: vec![file("b/d/e.txt", "changed")], ..Diffs::default() });
        Ok(())
    }

    #[tokio::test]
    async fn deleting_a_file_deletes_it() -> Result<(), anyhow::Error> {
        let diffs = diffs(&first_tree(), &first_tree().without("b/d/e.txt")).await?;

        assert_eq!(diffs, Diffs { delete: paths(&["b/d/e.txt"]), ..Diffs::default() });
        Ok(())
    }

    /// `b/d` kept its `FileId`, so it isn't read, though `b` around it changed.
    #[tokio::test]
    async fn a_folder_left_alone_beside_a_change_is_skipped() -> Result<(), anyhow::Error> {
        let diffs = diffs(&first_tree(), &first_tree().file("b/c.txt", "changed")).await?;

        assert_eq!(diffs, Diffs { write: vec![file("b/c.txt", "changed")], ..Diffs::default() });
        Ok(())
    }

    #[tokio::test]
    async fn adds_changes_and_deletes_at_once() -> Result<(), anyhow::Error> {
        let to = first_tree().file("a.txt", "changed").without("b/c.txt").file("b/d/z.txt", "z");

        let diffs = diffs(&first_tree(), &to).await?;

        assert_eq!(diffs, Diffs { delete: paths(&["b/c.txt"]), write: vec![file("a.txt", "changed"), file("b/d/z.txt", "z")] });
        Ok(())
    }
}

mod folders {
    use super::*;

    /// Deleting the folder deletes what's in it, so only the folder is listed.
    #[tokio::test]
    async fn deleting_a_folder_deletes_only_the_folder() -> Result<(), anyhow::Error> {
        let diffs = diffs(&first_tree(), &first_tree().without("b")).await?;

        assert_eq!(diffs, Diffs { delete: paths(&["b"]), ..Diffs::default() });
        Ok(())
    }

    #[tokio::test]
    async fn deleting_a_folder_inside_a_folder_deletes_only_that_folder() -> Result<(), anyhow::Error> {
        let diffs = diffs(&first_tree(), &first_tree().without("b/d")).await?;

        assert_eq!(diffs, Diffs { delete: paths(&["b/d"]), ..Diffs::default() });
        Ok(())
    }

    #[tokio::test]
    async fn deleting_folders_in_different_places_deletes_each() -> Result<(), anyhow::Error> {
        let diffs = diffs(&first_tree().file("f/g.txt", "g"), &first_tree().without("b/d").without("b/empty")).await?;

        assert_eq!(diffs, Diffs { delete: paths(&["b/d", "b/empty", "f"]), ..Diffs::default() });
        Ok(())
    }

    #[tokio::test]
    async fn adding_a_folder_writes_everything_under_it() -> Result<(), anyhow::Error> {
        let to = first_tree().file("x/w.txt", "w").file("x/y/z.txt", "z").dir("x/y/empty");

        let diffs = diffs(&first_tree(), &to).await?;

        assert_eq!(diffs, Diffs {
            write: vec![dir("x"), file("x/w.txt", "w"), dir("x/y"), dir("x/y/empty"), file("x/y/z.txt", "z")],
            ..Diffs::default()
        });
        Ok(())
    }

    #[tokio::test]
    async fn adding_a_folder_inside_a_folder_writes_only_the_new_folder() -> Result<(), anyhow::Error> {
        let diffs = diffs(&first_tree(), &first_tree().file("b/d/x/y.txt", "y")).await?;

        assert_eq!(diffs, Diffs { write: vec![dir("b/d/x"), file("b/d/x/y.txt", "y")], ..Diffs::default() });
        Ok(())
    }

    #[tokio::test]
    async fn adding_an_empty_folder_writes_it() -> Result<(), anyhow::Error> {
        let diffs = diffs(&first_tree(), &first_tree().dir("new")).await?;

        assert_eq!(diffs, Diffs { write: vec![dir("new")], ..Diffs::default() });
        Ok(())
    }

    #[tokio::test]
    async fn emptying_a_folder_deletes_what_was_in_it_and_keeps_the_folder() -> Result<(), anyhow::Error> {
        let diffs = diffs(&first_tree(), &first_tree().without("b/d/e.txt").dir("b/d")).await?;

        assert_eq!(diffs, Diffs { delete: paths(&["b/d/e.txt"]), ..Diffs::default() });
        Ok(())
    }

    #[tokio::test]
    async fn filling_an_empty_folder_writes_only_what_was_put_in_it() -> Result<(), anyhow::Error> {
        let diffs = diffs(&first_tree(), &first_tree().file("b/empty/new.txt", "n")).await?;

        assert_eq!(diffs, Diffs { write: vec![file("b/empty/new.txt", "n")], ..Diffs::default() });
        Ok(())
    }
}

/// A path that changes between a file and a folder is deleted and then written, since the caller deletes first.
mod kinds {
    use super::*;

    #[tokio::test]
    async fn a_file_becoming_a_folder_is_deleted_then_written_with_its_contents() -> Result<(), anyhow::Error> {
        let to = first_tree().without("a.txt").file("a.txt/x.txt", "x").dir("a.txt/empty");

        let diffs = diffs(&first_tree(), &to).await?;

        assert_eq!(diffs, Diffs {
            delete: paths(&["a.txt"]),
            write: vec![dir("a.txt"), dir("a.txt/empty"), file("a.txt/x.txt", "x")],
        });
        Ok(())
    }

    #[tokio::test]
    async fn a_file_becoming_an_empty_folder_is_deleted_then_written() -> Result<(), anyhow::Error> {
        let diffs = diffs(&first_tree(), &first_tree().without("b/c.txt").dir("b/c.txt")).await?;

        assert_eq!(diffs, Diffs { delete: paths(&["b/c.txt"]), write: vec![dir("b/c.txt")] });
        Ok(())
    }

    /// Nothing that was in the folder is listed: deleting the folder deletes it.
    #[tokio::test]
    async fn a_folder_becoming_a_file_is_deleted_then_written() -> Result<(), anyhow::Error> {
        let diffs = diffs(&first_tree(), &first_tree().without("b").file("b", "now a file")).await?;

        assert_eq!(diffs, Diffs { delete: paths(&["b"]), write: vec![file("b", "now a file")] });
        Ok(())
    }

    #[tokio::test]
    async fn an_empty_folder_becoming_a_file_is_deleted_then_written() -> Result<(), anyhow::Error> {
        let diffs = diffs(&first_tree(), &first_tree().without("b/empty").file("b/empty", "e")).await?;

        assert_eq!(diffs, Diffs { delete: paths(&["b/empty"]), write: vec![file("b/empty", "e")] });
        Ok(())
    }
}

mod renames {
    use super::*;

    #[tokio::test]
    async fn a_renamed_file_is_deleted_and_written() -> Result<(), anyhow::Error> {
        let diffs = diffs(&first_tree(), &first_tree().without("b/c.txt").file("b/moved.txt", "c")).await?;

        assert_eq!(diffs, Diffs { delete: paths(&["b/c.txt"]), write: vec![file("b/moved.txt", "c")] });
        Ok(())
    }

    /// Everything under it is written again, though none of it changed.
    #[tokio::test]
    async fn a_renamed_folder_is_deleted_and_written_with_its_contents() -> Result<(), anyhow::Error> {
        let to = first_tree().without("b").file("n/c.txt", "c").file("n/d/e.txt", "e").dir("n/empty");

        let diffs = diffs(&first_tree(), &to).await?;

        assert_eq!(diffs, Diffs {
            delete: paths(&["b"]),
            write: vec![dir("n"), file("n/c.txt", "c"), dir("n/d"), file("n/d/e.txt", "e"), dir("n/empty")],
        });
        Ok(())
    }
}

/// `None` is an empty tree: a workspace with no commit yet, or a branch that has none.
mod no_tree {
    use super::*;

    #[tokio::test]
    async fn from_none_everything_is_written() -> Result<(), anyhow::Error> {
        let diffs = diffs_with(None, Some(&first_tree())).await?;

        assert_eq!(diffs, Diffs {
            write: vec![file("a.txt", "a"), dir("b"), file("b/c.txt", "c"), dir("b/d"), file("b/d/e.txt", "e"), dir("b/empty")],
            ..Diffs::default()
        });
        Ok(())
    }

    #[tokio::test]
    async fn to_none_only_the_top_level_is_deleted() -> Result<(), anyhow::Error> {
        let diffs = diffs_with(Some(&first_tree()), None).await?;

        assert_eq!(diffs, Diffs { delete: paths(&["a.txt", "b"]), ..Diffs::default() });
        Ok(())
    }

    #[tokio::test]
    async fn none_to_none_has_nothing_to_do() -> Result<(), anyhow::Error> {
        assert_eq!(diffs_with(None, None).await?, Diffs::default());
        Ok(())
    }

    #[tokio::test]
    async fn none_to_an_empty_tree_has_nothing_to_do() -> Result<(), anyhow::Error> {
        assert_eq!(diffs_with(None, Some(&Tree::new())).await?, Diffs::default());
        Ok(())
    }

    /// A folder `FileId` with nothing in it reads as an empty tree, so a root that doesn't exist does too.
    #[tokio::test]
    async fn a_missing_root_reads_as_an_empty_tree() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let c1 = repo.commit(repo.main, &Tree::new().file("a.txt", "a")).await?;
        let root = repo.root_file_id(c1).await?;
        let missing = FileId::new(&jiff::Timestamp::now());
        let (mut delete, mut write) = (vec![], vec![]);

        find_diffs(&mut repo.db, &mut delete, &mut write, Some(missing), Some(root)).await?;

        assert_eq!(Diffs::sorted(delete, write), Diffs { write: vec![file("a.txt", "a")], ..Diffs::default() });
        Ok(())
    }
}

/// It adds to the lists it's given, keeping what's in them.
#[tokio::test]
async fn adds_to_what_the_lists_already_hold() -> Result<(), anyhow::Error> {
    let mut repo = TestRepo::new().await?;
    let c1 = repo.commit(repo.main, &first_tree()).await?;
    let c2 = repo.commit(repo.main, &first_tree().without("a.txt").file("z.txt", "z")).await?;
    let (root1, root2) = (repo.root_file_id(c1).await?, repo.root_file_id(c2).await?);
    let mut delete = paths(&["earlier"]);
    let mut write = vec![dir("earlier")];

    find_diffs(&mut repo.db, &mut delete, &mut write, Some(root1), Some(root2)).await?;

    assert_eq!(delete, paths(&["earlier", "a.txt"]));
    assert_eq!(write, vec![dir("earlier"), file("z.txt", "z")]);
    Ok(())
}

/// Rows a tree's entries need that are missing. Paths are looked up in batches, which say which one is missing; entries
/// are read through each entry's relation, whose errors are the database's own and don't say which.
mod errors {
    use super::*;

    /// Deletes the path or the committed file of the entry at `path` in the second commit, and gives the error, with
    /// that entry's `FileId` replaced by `FILE_ID`.
    async fn missing_row(to: &Tree, path: &str, delete_path: bool) -> Result<String, anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let c1 = repo.commit(repo.main, &first_tree()).await?;
        let c2 = repo.commit(repo.main, to).await?;
        let (root1, root2) = (repo.root_file_id(c1).await?, repo.root_file_id(c2).await?);
        let file_id = repo.file_ids(c2).await?[path];
        match delete_path {
            true => FilePath::filter_by_file_id(file_id).delete().exec(&mut repo.db).await?,
            false => CommittedFile::filter_by_file_id(file_id).delete().exec(&mut repo.db).await?,
        }

        let (mut delete, mut write) = (vec![], vec![]);
        let err = find_diffs(&mut repo.db, &mut delete, &mut write, Some(root1), Some(root2)).await.expect_err("found diffs with a row missing");
        Ok(format!("{err:#}").replace(&format!("{file_id:?}"), "FILE_ID"))
    }

    #[tokio::test]
    async fn a_changed_entry_with_no_path_is_an_error() -> Result<(), anyhow::Error> {
        let to = first_tree().file("b/d/e.txt", "changed");
        assert_eq!(missing_row(&to, "b/d/e.txt", true).await?, "Path with FILE_ID not found");
        Ok(())
    }

    #[tokio::test]
    async fn a_changed_entry_with_no_committed_file_is_an_error() -> Result<(), anyhow::Error> {
        let to = first_tree().file("b/d/e.txt", "changed");
        assert_eq!(missing_row(&to, "b/d/e.txt", false).await?, "record not found: CommittedFile");
        Ok(())
    }

    /// Read while writing everything under an added folder.
    #[tokio::test]
    async fn an_entry_with_no_path_in_an_added_folder_is_an_error() -> Result<(), anyhow::Error> {
        let to = first_tree().file("x/y/z.txt", "z");
        assert_eq!(missing_row(&to, "x/y/z.txt", true).await?, "record not found: FilePath");
        Ok(())
    }

    #[tokio::test]
    async fn an_entry_with_no_committed_file_in_an_added_folder_is_an_error() -> Result<(), anyhow::Error> {
        let to = first_tree().file("x/y/z.txt", "z");
        assert_eq!(missing_row(&to, "x/y/z.txt", false).await?, "record not found: CommittedFile");
        Ok(())
    }
}

/// Applying the diffs to `from` gives `to`, and nothing in them is needless.
mod applying {
    use super::*;

    /// A tree's entries as `find_diffs` gives them.
    fn entries(tree: &Tree) -> BTreeMap<String, FileEntry> {
        tree.entries().iter()
            .map(|(path, entry)| (path.clone(), match entry {
                TreeEntry::Dir => FileEntry::Directory,
                TreeEntry::File(contents) => FileEntry::File(vec![BlobId::new(contents)]),
            }))
            .collect()
    }

    fn is_under(path: &str, folder: &str) -> bool {
        path.strip_prefix(folder).is_some_and(|rest| rest.starts_with('/'))
    }

    /// Deletes and then writes the diffs between `from` and `to` on `from`'s entries, as `switch` does on disk, and
    /// checks it gives `to` with nothing needless along the way.
    async fn check(from: &Tree, to: &Tree) -> Result<(), anyhow::Error> {
        let Diffs { delete, write } = diffs(from, to).await?;
        let (from_entries, to_entries) = (entries(from), entries(to));
        let mut entries = from_entries.clone();

        for path in &delete {
            anyhow::ensure!(entries.contains_key(path), "{path} is deleted, but isn't there (deletes: {delete:?})");
            let kept = to_entries.get(path).is_some_and(|entry| entry.is_dir() == from_entries[path].is_dir());
            anyhow::ensure!(!kept, "{path} is deleted, but is still a {} after", if from_entries[path].is_dir() { "folder" } else { "file" });
            entries.retain(|other_path, _| other_path != path && !is_under(other_path, path));
        }

        let mut written = std::collections::HashSet::new();
        for (path, entry) in &write {
            anyhow::ensure!(written.insert(path), "{path} is written twice");
            anyhow::ensure!(entries.get(path) != Some(entry), "{path} is written, but is already {entry:?}");
            entries.insert(path.clone(), entry.clone());
        }

        anyhow::ensure!(entries == to_entries, "applying deletes {delete:?} and writes {write:?} gives {entries:?}");
        Ok(())
    }

    #[tokio::test]
    async fn the_examples_above() -> Result<(), anyhow::Error> {
        let tos = [
            first_tree(),
            Tree::new(),
            first_tree().without("b").file("b", "now a file"),
            first_tree().without("a.txt").file("a.txt/x.txt", "x"),
            first_tree().without("b").file("n/c.txt", "c").file("n/d/e.txt", "e").dir("n/empty"),
            first_tree().without("b/d/e.txt").file("b/empty/new.txt", "n"),
        ];
        for to in tos {
            check(&first_tree(), &to).await?;
            check(&to, &first_tree()).await?;
        }
        Ok(())
    }

    /// Up to three levels of names from `a`, `b` and `c`, so two trees share many paths.
    fn any_path() -> impl Strategy<Value = String> {
        prop::collection::vec(prop::sample::select(vec!["a", "b", "c"]), 1..=3).prop_map(|names| names.join("/"))
    }

    /// Files with one of two contents and empty folders, skipping any that would clash with one already there.
    fn any_tree() -> impl Strategy<Value = Tree> {
        prop::collection::vec((any_path(), prop::option::of(prop::sample::select(vec!["1", "2"]))), 0..12).prop_map(|entries| {
            entries.into_iter().fold(Tree::new(), |tree, (path, contents)| {
                let parent_is_a_file = path.match_indices('/')
                    .any(|(i, _)| matches!(tree.get(&path[..i]), Some(TreeEntry::File(_))));
                match (contents, tree.get(&path)) {
                    _ if parent_is_a_file => tree,
                    (Some(contents), None | Some(TreeEntry::File(_))) => tree.file(&path, contents),
                    (None, None | Some(TreeEntry::Dir)) => tree.dir(&path),
                    _ => tree,
                }
            })
        })
    }

    proptest! {
        // Each case commits two trees, about 80 ms in a debug build, so fewer cases than the default
        #![proptest_config(ProptestConfig::with_cases(64))]

        #[test]
        fn applying_the_diffs_gives_the_new_tree(from in any_tree(), to in any_tree()) {
            let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build()?;
            if let Err(err) = runtime.block_on(check(&from, &to)) {
                prop_assert!(false, "{err:#}");
            }
        }
    }
}
