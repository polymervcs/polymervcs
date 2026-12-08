//! `find_changes`, what changed between two trees: the server runs it on every commit to record the commit's changes,
//! and to find the files a commit touched for locks. Unchanged files and folders keep their `FileId` from the parent
//! commit, so only the rest are compared. The trees alone can't tell a rename from a delete and an add, so the caller
//! says what was renamed: the client sends the renames it recorded.
//!
//! Each list is sorted. A folder is never "changed" itself (only what's in it is), but `dir_paths` says which of the
//! listed paths are folders.

use std::collections::HashSet;

use common::{
    db::{
        committedfile::CommittedFile,
        diff::{Rename, TreeChanges, find_changes},
        file::FileId,
        filepath::FilePath,
    },
    testing::{TestRepo, Tree},
};

fn rename(new_path: &str, old_path: &str) -> Rename {
    Rename { new_path: new_path.to_string(), old_path: old_path.to_string() }
}

fn paths(paths: &[&str]) -> Vec<String> {
    paths.iter().map(|path| path.to_string()).collect()
}

fn dirs(paths: &[&str]) -> HashSet<String> {
    paths.iter().map(|path| path.to_string()).collect()
}

/// Every order of `renames`, since the client sends them in no particular order (they come out of a `HashMap`).
fn orders(renames: &[Rename]) -> Vec<Vec<Rename>> {
    if renames.len() <= 1 {
        return vec![renames.to_vec()];
    }
    let mut orders = vec![];
    for (i, first) in renames.iter().enumerate() {
        let mut rest = renames.to_vec();
        rest.remove(i);
        for mut order in self::orders(&rest) {
            order.insert(0, first.clone());
            orders.push(order);
        }
    }
    orders
}

/// Commits `before` and then `after` on `main`, and finds the changes from the first to the second.
async fn changes(before: &Tree, after: &Tree, renames: &[Rename]) -> Result<TreeChanges, anyhow::Error> {
    let mut repo = TestRepo::new().await?;
    let c1 = repo.commit(repo.main, before).await?;
    let c2 = repo.commit(repo.main, after).await?;
    let (root1, root2) = (repo.root_file_id(c1).await?, repo.root_file_id(c2).await?);
    find_changes(&mut repo.db, Some(root1), Some(root2), renames).await
}

/// [`changes`] with the renames in every order, checking each order gives the same changes.
async fn changes_in_any_order(before: &Tree, after: &Tree, renames: &[Rename]) -> Result<TreeChanges, anyhow::Error> {
    let first = changes(before, after, renames).await?;
    for order in orders(renames) {
        assert_eq!(changes(before, after, &order).await?, first, "with the renames in the order {order:?}");
    }
    Ok(first)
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

    #[tokio::test]
    async fn the_same_tree_committed_again_has_no_changes() -> Result<(), anyhow::Error> {
        let changes = changes(&first_tree(), &first_tree(), &[]).await?;

        assert_eq!(changes, TreeChanges::default());
        assert!(changes.is_empty());
        Ok(())
    }

    #[tokio::test]
    async fn the_same_root_on_both_sides_has_no_changes() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let c1 = repo.commit(repo.main, &first_tree()).await?;
        let root = repo.root_file_id(c1).await?;

        let changes = find_changes(&mut repo.db, Some(root), Some(root), &[rename("x.txt", "a.txt")]).await?;

        assert_eq!(changes, TreeChanges::default());
        Ok(())
    }

    #[tokio::test]
    async fn two_empty_trees_have_no_changes() -> Result<(), anyhow::Error> {
        assert_eq!(changes(&Tree::new(), &Tree::new(), &[]).await?, TreeChanges::default());
        Ok(())
    }
}

mod files {
    use super::*;

    #[tokio::test]
    async fn adding_a_file() -> Result<(), anyhow::Error> {
        let changes = changes(&first_tree(), &first_tree().file("z.txt", "z"), &[]).await?;

        assert_eq!(changes, TreeChanges { added: paths(&["z.txt"]), ..TreeChanges::default() });
        Ok(())
    }

    /// The folders it's in got new `FileId`s, but they're still folders, so they aren't listed.
    #[tokio::test]
    async fn adding_a_file_in_a_folder_lists_only_the_file() -> Result<(), anyhow::Error> {
        let changes = changes(&first_tree(), &first_tree().file("b/d/z.txt", "z"), &[]).await?;

        assert_eq!(changes, TreeChanges { added: paths(&["b/d/z.txt"]), ..TreeChanges::default() });
        Ok(())
    }

    #[tokio::test]
    async fn deleting_a_file() -> Result<(), anyhow::Error> {
        let changes = changes(&first_tree(), &first_tree().without("b/d/e.txt"), &[]).await?;

        assert_eq!(changes, TreeChanges { deleted: paths(&["b/d/e.txt"]), ..TreeChanges::default() });
        Ok(())
    }

    #[tokio::test]
    async fn changing_a_file() -> Result<(), anyhow::Error> {
        let changes = changes(&first_tree(), &first_tree().file("a.txt", "changed"), &[]).await?;

        assert_eq!(changes, TreeChanges { changed: paths(&["a.txt"]), ..TreeChanges::default() });
        Ok(())
    }

    #[tokio::test]
    async fn changing_a_file_in_a_folder_lists_only_the_file() -> Result<(), anyhow::Error> {
        let changes = changes(&first_tree(), &first_tree().file("b/d/e.txt", "changed"), &[]).await?;

        assert_eq!(changes, TreeChanges { changed: paths(&["b/d/e.txt"]), ..TreeChanges::default() });
        Ok(())
    }

    #[tokio::test]
    async fn several_changes_are_each_listed_once_and_sorted() -> Result<(), anyhow::Error> {
        let before = first_tree().file("m.txt", "m").file("b/f.txt", "f").file("y.txt", "y");
        let after = before.clone()
            .file("y.txt", "y2").file("b/d/e.txt", "e2").file("a.txt", "a2")
            .file("x.txt", "x").file("b/a.txt", "a").file("b/d/z.txt", "z")
            .without("m.txt").without("b/f.txt").without("b/c.txt");

        let changes = changes(&before, &after, &[]).await?;

        assert_eq!(changes, TreeChanges {
            changed: paths(&["a.txt", "b/d/e.txt", "y.txt"]),
            added: paths(&["b/a.txt", "b/d/z.txt", "x.txt"]),
            deleted: paths(&["b/c.txt", "b/f.txt", "m.txt"]),
            ..TreeChanges::default()
        });
        Ok(())
    }
}

mod folders {
    use super::*;

    /// Everything under it is listed too, each path once.
    #[tokio::test]
    async fn adding_a_folder_with_contents() -> Result<(), anyhow::Error> {
        let after = first_tree().file("f/g.txt", "g").file("f/h/i.txt", "i").dir("f/h/empty").dir("f/empty");

        let changes = changes(&first_tree(), &after, &[]).await?;

        assert_eq!(changes, TreeChanges {
            added: paths(&["f", "f/empty", "f/g.txt", "f/h", "f/h/empty", "f/h/i.txt"]),
            dir_paths: dirs(&["f", "f/empty", "f/h", "f/h/empty"]),
            ..TreeChanges::default()
        });
        Ok(())
    }

    #[tokio::test]
    async fn deleting_a_folder_with_contents() -> Result<(), anyhow::Error> {
        let after = Tree::new().file("a.txt", "a");

        let changes = changes(&first_tree(), &after, &[]).await?;

        assert_eq!(changes, TreeChanges {
            deleted: paths(&["b", "b/c.txt", "b/d", "b/d/e.txt", "b/empty"]),
            dir_paths: dirs(&["b", "b/d", "b/empty"]),
            ..TreeChanges::default()
        });
        Ok(())
    }

    #[tokio::test]
    async fn adding_and_deleting_an_empty_folder() -> Result<(), anyhow::Error> {
        let added = changes(&first_tree(), &first_tree().dir("b/d/new"), &[]).await?;
        let deleted = changes(&first_tree(), &first_tree().without("b/empty"), &[]).await?;

        assert_eq!(added, TreeChanges { added: paths(&["b/d/new"]), dir_paths: dirs(&["b/d/new"]), ..TreeChanges::default() });
        assert_eq!(deleted, TreeChanges { deleted: paths(&["b/empty"]), dir_paths: dirs(&["b/empty"]), ..TreeChanges::default() });
        Ok(())
    }

    /// The path is changed, as a folder; what's in the folder is added.
    #[tokio::test]
    async fn a_file_becoming_a_folder() -> Result<(), anyhow::Error> {
        let after = first_tree().without("a.txt").file("a.txt/x.txt", "x").dir("a.txt/y");

        let changes = changes(&first_tree(), &after, &[]).await?;

        assert_eq!(changes, TreeChanges {
            changed: paths(&["a.txt"]),
            added: paths(&["a.txt/x.txt", "a.txt/y"]),
            dir_paths: dirs(&["a.txt", "a.txt/y"]),
            ..TreeChanges::default()
        });
        Ok(())
    }

    /// The path is changed, as a file, so it isn't in `dir_paths`; what was in the folder is deleted.
    #[tokio::test]
    async fn a_folder_becoming_a_file() -> Result<(), anyhow::Error> {
        let after = Tree::new().file("a.txt", "a").file("b", "now a file");

        let changes = changes(&first_tree(), &after, &[]).await?;

        assert_eq!(changes, TreeChanges {
            changed: paths(&["b"]),
            deleted: paths(&["b/c.txt", "b/d", "b/d/e.txt", "b/empty"]),
            dir_paths: dirs(&["b/d", "b/empty"]),
            ..TreeChanges::default()
        });
        Ok(())
    }
}

mod renames {
    use super::*;

    #[tokio::test]
    async fn renaming_a_file() -> Result<(), anyhow::Error> {
        let after = first_tree().without("b/c.txt").file("b/d/moved.txt", "c");

        let changes = changes(&first_tree(), &after, &[rename("b/d/moved.txt", "b/c.txt")]).await?;

        assert_eq!(changes, TreeChanges { renamed: vec![rename("b/d/moved.txt", "b/c.txt")], ..TreeChanges::default() });
        Ok(())
    }

    /// The trees alone can't tell, so without the rename it's a delete and an add.
    #[tokio::test]
    async fn a_rename_not_given_is_a_delete_and_an_add() -> Result<(), anyhow::Error> {
        let after = first_tree().without("b/c.txt").file("b/d/moved.txt", "c");

        let changes = changes(&first_tree(), &after, &[]).await?;

        assert_eq!(changes, TreeChanges { added: paths(&["b/d/moved.txt"]), deleted: paths(&["b/c.txt"]), ..TreeChanges::default() });
        Ok(())
    }

    #[tokio::test]
    async fn renaming_and_changing_a_file() -> Result<(), anyhow::Error> {
        let after = first_tree().without("a.txt").file("z.txt", "changed");

        let changes = changes(&first_tree(), &after, &[rename("z.txt", "a.txt")]).await?;

        assert_eq!(changes, TreeChanges { renamed_and_changed: vec![rename("z.txt", "a.txt")], ..TreeChanges::default() });
        Ok(())
    }

    #[tokio::test]
    async fn renames_are_sorted_by_new_path() -> Result<(), anyhow::Error> {
        let before = Tree::new().file("1.txt", "1").file("2.txt", "2").file("3.txt", "3").file("4.txt", "4");
        let after = Tree::new().file("a.txt", "3").file("b.txt", "2").file("c.txt", "1 changed").file("d.txt", "4 changed");
        let renames = [rename("b.txt", "2.txt"), rename("d.txt", "4.txt"), rename("a.txt", "3.txt"), rename("c.txt", "1.txt")];

        let changes = changes(&before, &after, &renames).await?;

        assert_eq!(changes, TreeChanges {
            renamed: vec![rename("a.txt", "3.txt"), rename("b.txt", "2.txt")],
            renamed_and_changed: vec![rename("c.txt", "1.txt"), rename("d.txt", "4.txt")],
            ..TreeChanges::default()
        });
        Ok(())
    }

    /// Only the folder is listed: its contents moved with it, and a folder is never "renamed and changed".
    #[tokio::test]
    async fn renaming_a_folder_with_its_contents_unchanged() -> Result<(), anyhow::Error> {
        let after = Tree::new().file("a.txt", "a").file("new/c.txt", "c").file("new/d/e.txt", "e").dir("new/empty");

        let changes = changes(&first_tree(), &after, &[rename("new", "b")]).await?;

        assert_eq!(changes, TreeChanges { renamed: vec![rename("new", "b")], dir_paths: dirs(&["new"]), ..TreeChanges::default() });
        Ok(())
    }

    /// What's different from before is listed under the new path: changed when it was there before (as a file or a
    /// folder), otherwise added or deleted.
    #[tokio::test]
    async fn renaming_a_folder_with_some_contents_changed() -> Result<(), anyhow::Error> {
        let before = Tree::new()
            .file("old/same.txt", "same")
            .file("old/changed.txt", "before")
            .file("old/gone.txt", "gone")
            .file("old/sub/same.txt", "same")
            .file("old/sub/changed.txt", "before")
            .file("old/to_folder", "file")
            .file("old/to_file/x.txt", "x");
        let after = Tree::new()
            .file("new/same.txt", "same")
            .file("new/changed.txt", "after")
            .file("new/added.txt", "added")
            .file("new/sub/same.txt", "same")
            .file("new/sub/changed.txt", "after")
            .file("new/to_folder/y.txt", "y")
            .file("new/to_file", "file");

        let changes = changes(&before, &after, &[rename("new", "old")]).await?;

        assert_eq!(changes, TreeChanges {
            changed: paths(&["new/changed.txt", "new/sub/changed.txt", "new/to_file", "new/to_folder"]),
            added: paths(&["new/added.txt", "new/to_folder/y.txt"]),
            deleted: paths(&["old/gone.txt", "old/to_file/x.txt"]),
            renamed: vec![rename("new", "old")],
            renamed_and_changed: vec![],
            dir_paths: dirs(&["new", "new/to_folder"]),
        });
        Ok(())
    }

    /// Two files in a renamed folder swapped names: each is paired with where it came from, not with what was at its
    /// new name before, whatever order the renames are given in.
    #[tokio::test]
    async fn renames_inside_a_renamed_folder() -> Result<(), anyhow::Error> {
        let before = Tree::new().file("old/a.txt", "a").file("old/b.txt", "b").file("old/c.txt", "c");
        let after = Tree::new().file("new/a.txt", "b").file("new/b.txt", "a").file("new/c.txt", "c");
        let renames = [rename("new", "old"), rename("new/a.txt", "old/b.txt"), rename("new/b.txt", "old/a.txt")];

        let changes = changes_in_any_order(&before, &after, &renames).await?;

        assert_eq!(changes, TreeChanges {
            renamed: vec![rename("new", "old"), rename("new/a.txt", "old/b.txt"), rename("new/b.txt", "old/a.txt")],
            dir_paths: dirs(&["new"]),
            ..TreeChanges::default()
        });
        Ok(())
    }

    /// A renamed folder in a renamed folder takes its contents with it, rather than the folder that took its old
    /// name (which here was deleted).
    #[tokio::test]
    async fn a_renamed_folder_inside_a_renamed_folder() -> Result<(), anyhow::Error> {
        let before = Tree::new().file("old/inner/z.txt", "z").file("old/inner2/z.txt", "other z");
        let after = Tree::new().file("new/inner2/z.txt", "z");
        let renames = [rename("new", "old"), rename("new/inner2", "old/inner")];

        let changes = changes_in_any_order(&before, &after, &renames).await?;

        assert_eq!(changes, TreeChanges {
            deleted: paths(&["old/inner2", "old/inner2/z.txt"]),
            renamed: vec![rename("new", "old"), rename("new/inner2", "old/inner")],
            dir_paths: dirs(&["new", "new/inner2", "old/inner2"]),
            ..TreeChanges::default()
        });
        Ok(())
    }

    /// A file moved out of a renamed folder, and a new file put where it would have been: the new file is added, not
    /// paired with the one that moved out, whatever order the renames are given in.
    #[tokio::test]
    async fn a_file_moved_out_of_a_renamed_folder_and_replaced() -> Result<(), anyhow::Error> {
        let before = Tree::new().file("old/f.txt", "f").file("old/g.txt", "g");
        let after = Tree::new().file("new/f.txt", "a new f").file("new/g.txt", "g").file("top.txt", "f");
        let renames = [rename("new", "old"), rename("top.txt", "old/f.txt")];

        let changes = changes_in_any_order(&before, &after, &renames).await?;

        assert_eq!(changes, TreeChanges {
            added: paths(&["new/f.txt"]),
            renamed: vec![rename("new", "old"), rename("top.txt", "old/f.txt")],
            dir_paths: dirs(&["new"]),
            ..TreeChanges::default()
        });
        Ok(())
    }

    /// The same for a folder moved out, which takes what's in it along.
    #[tokio::test]
    async fn a_folder_moved_out_of_a_renamed_folder_and_replaced() -> Result<(), anyhow::Error> {
        let before = Tree::new().file("old/sub/q.txt", "q").file("old/g.txt", "g");
        let after = Tree::new().file("new/sub/q.txt", "a new q").file("new/g.txt", "g").file("top/q.txt", "q");
        let renames = [rename("new", "old"), rename("top", "old/sub")];

        let changes = changes_in_any_order(&before, &after, &renames).await?;

        assert_eq!(changes, TreeChanges {
            added: paths(&["new/sub", "new/sub/q.txt"]),
            renamed: vec![rename("new", "old"), rename("top", "old/sub")],
            dir_paths: dirs(&["new", "new/sub", "top"]),
            ..TreeChanges::default()
        });
        Ok(())
    }

    /// A file moved into a renamed folder, to the name of one that was deleted there.
    #[tokio::test]
    async fn a_file_moved_into_a_renamed_folder_over_a_deleted_one() -> Result<(), anyhow::Error> {
        let before = Tree::new().file("old/f.txt", "old f").file("top.txt", "top");
        let after = Tree::new().file("new/f.txt", "top");
        let renames = [rename("new", "old"), rename("new/f.txt", "top.txt")];

        let changes = changes_in_any_order(&before, &after, &renames).await?;

        assert_eq!(changes, TreeChanges {
            deleted: paths(&["old/f.txt"]),
            renamed: vec![rename("new", "old"), rename("new/f.txt", "top.txt")],
            dir_paths: dirs(&["new"]),
            ..TreeChanges::default()
        });
        Ok(())
    }
}

/// A rename that isn't an added entry and a deleted entry of the same kind is left out, and the paths are listed as
/// they would be without it.
mod ignored_renames {
    use super::*;

    #[tokio::test]
    async fn when_the_new_path_was_there_before() -> Result<(), anyhow::Error> {
        let after = first_tree().without("b/c.txt");

        let changes = changes(&first_tree(), &after, &[rename("a.txt", "b/c.txt")]).await?;

        assert_eq!(changes, TreeChanges { deleted: paths(&["b/c.txt"]), ..TreeChanges::default() });
        Ok(())
    }

    #[tokio::test]
    async fn when_the_new_path_was_changed() -> Result<(), anyhow::Error> {
        let after = first_tree().without("b/c.txt").file("a.txt", "c");

        let changes = changes(&first_tree(), &after, &[rename("a.txt", "b/c.txt")]).await?;

        assert_eq!(changes, TreeChanges { changed: paths(&["a.txt"]), deleted: paths(&["b/c.txt"]), ..TreeChanges::default() });
        Ok(())
    }

    #[tokio::test]
    async fn when_the_old_path_is_still_there() -> Result<(), anyhow::Error> {
        let after = first_tree().file("copy.txt", "a");

        let changes = changes(&first_tree(), &after, &[rename("copy.txt", "a.txt")]).await?;

        assert_eq!(changes, TreeChanges { added: paths(&["copy.txt"]), ..TreeChanges::default() });
        Ok(())
    }

    #[tokio::test]
    async fn when_neither_path_is_in_either_tree() -> Result<(), anyhow::Error> {
        let changes = changes(&first_tree(), &first_tree().file("a.txt", "changed"), &[rename("x", "y")]).await?;

        assert_eq!(changes, TreeChanges { changed: paths(&["a.txt"]), ..TreeChanges::default() });
        Ok(())
    }

    /// Two files that swapped names are each at a path that's in both trees, so they're changed.
    #[tokio::test]
    async fn when_two_files_swap_names() -> Result<(), anyhow::Error> {
        let before = Tree::new().file("a.txt", "a").file("b.txt", "b");
        let after = Tree::new().file("a.txt", "b").file("b.txt", "a");

        let changes = changes(&before, &after, &[rename("a.txt", "b.txt"), rename("b.txt", "a.txt")]).await?;

        assert_eq!(changes, TreeChanges { changed: paths(&["a.txt", "b.txt"]), ..TreeChanges::default() });
        Ok(())
    }

    #[tokio::test]
    async fn when_a_file_becomes_a_folder() -> Result<(), anyhow::Error> {
        let after = first_tree().without("a.txt").file("f/a.txt", "a");

        let changes = changes(&first_tree(), &after, &[rename("f", "a.txt")]).await?;

        assert_eq!(changes, TreeChanges {
            added: paths(&["f", "f/a.txt"]),
            deleted: paths(&["a.txt"]),
            dir_paths: dirs(&["f"]),
            ..TreeChanges::default()
        });
        Ok(())
    }

    #[tokio::test]
    async fn when_a_folder_becomes_a_file() -> Result<(), anyhow::Error> {
        let after = Tree::new().file("a.txt", "a").file("f.txt", "c");

        let changes = changes(&first_tree(), &after, &[rename("f.txt", "b")]).await?;

        assert_eq!(changes, TreeChanges {
            added: paths(&["f.txt"]),
            deleted: paths(&["b", "b/c.txt", "b/d", "b/d/e.txt", "b/empty"]),
            dir_paths: dirs(&["b", "b/d", "b/empty"]),
            ..TreeChanges::default()
        });
        Ok(())
    }

    /// The first takes both paths, so the second finds neither.
    #[tokio::test]
    async fn when_given_again() -> Result<(), anyhow::Error> {
        let after = first_tree().without("a.txt").file("z.txt", "a");

        let changes = changes(&first_tree(), &after, &[rename("z.txt", "a.txt"), rename("z.txt", "a.txt")]).await?;

        assert_eq!(changes, TreeChanges { renamed: vec![rename("z.txt", "a.txt")], ..TreeChanges::default() });
        Ok(())
    }

    /// Two renames to the same new path: the one given first is taken, and the other's old path stays deleted.
    #[tokio::test]
    async fn when_another_rename_took_its_new_path() -> Result<(), anyhow::Error> {
        let before = Tree::new().file("x.txt", "x").file("y.txt", "y");
        let after = Tree::new().file("z.txt", "x");

        let x_first = changes(&before, &after, &[rename("z.txt", "x.txt"), rename("z.txt", "y.txt")]).await?;
        let y_first = changes(&before, &after, &[rename("z.txt", "y.txt"), rename("z.txt", "x.txt")]).await?;

        assert_eq!(x_first, TreeChanges { deleted: paths(&["y.txt"]), renamed: vec![rename("z.txt", "x.txt")], ..TreeChanges::default() });
        assert_eq!(y_first, TreeChanges { deleted: paths(&["x.txt"]), renamed_and_changed: vec![rename("z.txt", "y.txt")], ..TreeChanges::default() });
        Ok(())
    }
}

/// `None` is an empty tree: the first commit has no parent tree, and a tree can be compared with nothing.
mod no_tree {
    use super::*;

    async fn changes_with(from: Option<&Tree>, to: Option<&Tree>, renames: &[Rename]) -> Result<TreeChanges, anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let mut root = async |tree: Option<&Tree>| -> Result<Option<FileId>, anyhow::Error> {
            let Some(tree) = tree else { return Ok(None) };
            let commit_id = repo.commit(repo.main, tree).await?;
            Ok(Some(repo.root_file_id(commit_id).await?))
        };
        let from = root(from).await?;
        let to = root(to).await?;
        find_changes(&mut repo.db, from, to, renames).await
    }

    #[tokio::test]
    async fn from_none_everything_is_added() -> Result<(), anyhow::Error> {
        let changes = changes_with(None, Some(&first_tree()), &[rename("x", "a.txt")]).await?;

        assert_eq!(changes, TreeChanges {
            added: paths(&["a.txt", "b", "b/c.txt", "b/d", "b/d/e.txt", "b/empty"]),
            dir_paths: dirs(&["b", "b/d", "b/empty"]),
            ..TreeChanges::default()
        });
        Ok(())
    }

    #[tokio::test]
    async fn to_none_everything_is_deleted() -> Result<(), anyhow::Error> {
        let changes = changes_with(Some(&first_tree()), None, &[rename("a.txt", "x")]).await?;

        assert_eq!(changes, TreeChanges {
            deleted: paths(&["a.txt", "b", "b/c.txt", "b/d", "b/d/e.txt", "b/empty"]),
            dir_paths: dirs(&["b", "b/d", "b/empty"]),
            ..TreeChanges::default()
        });
        Ok(())
    }

    #[tokio::test]
    async fn none_to_none_has_no_changes() -> Result<(), anyhow::Error> {
        assert_eq!(changes_with(None, None, &[]).await?, TreeChanges::default());
        Ok(())
    }

    #[tokio::test]
    async fn none_to_an_empty_tree_has_no_changes() -> Result<(), anyhow::Error> {
        assert_eq!(changes_with(None, Some(&Tree::new()), &[]).await?, TreeChanges::default());
        Ok(())
    }

    /// A folder `FileId` with nothing in it reads as an empty tree, so a root that doesn't exist does too.
    #[tokio::test]
    async fn a_missing_root_reads_as_an_empty_tree() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let c1 = repo.commit(repo.main, &Tree::new().file("a.txt", "a")).await?;
        let root = repo.root_file_id(c1).await?;
        let missing = FileId::new(&jiff::Timestamp::now());

        let changes = find_changes(&mut repo.db, Some(missing), Some(root), &[]).await?;

        assert_eq!(changes, TreeChanges { added: paths(&["a.txt"]), ..TreeChanges::default() });
        Ok(())
    }
}

/// Rows a tree's entries need that are missing.
mod errors {
    use super::*;

    async fn missing_row(delete_path: bool) -> Result<String, anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let c1 = repo.commit(repo.main, &first_tree()).await?;
        let c2 = repo.commit(repo.main, &first_tree().file("b/d/e.txt", "changed")).await?;
        let (root1, root2) = (repo.root_file_id(c1).await?, repo.root_file_id(c2).await?);
        let file_id = repo.file_ids(c2).await?["b/d/e.txt"];
        match delete_path {
            true => FilePath::filter_by_file_id(file_id).delete().exec(&mut repo.db).await?,
            false => CommittedFile::filter_by_file_id(file_id).delete().exec(&mut repo.db).await?,
        }

        let err = find_changes(&mut repo.db, Some(root1), Some(root2), &[]).await.expect_err("found changes with a row missing");
        Ok(format!("{err:#}").replace(&format!("{file_id:?}"), "FILE_ID"))
    }

    #[tokio::test]
    async fn an_entry_with_no_path_is_an_error() -> Result<(), anyhow::Error> {
        assert_eq!(missing_row(true).await?, "Path with FILE_ID not found");
        Ok(())
    }

    #[tokio::test]
    async fn an_entry_with_no_committed_file_is_an_error() -> Result<(), anyhow::Error> {
        assert_eq!(missing_row(false).await?, "CommittedFile FILE_ID not found");
        Ok(())
    }
}
