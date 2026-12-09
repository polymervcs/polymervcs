//! `find_entries`, the entries at some paths of a tree: the server uses it to find what a lock request's files were in
//! the destination branch's latest commit. It reads only the folders above the paths asked for, and leaves out any
//! path that isn't in the tree.

use std::collections::{BTreeMap, HashSet};

use common::{
    db::{
        blob::BlobId,
        committedfile::CommittedFile,
        diff::find_entries,
        file::{FileEntry, FileId},
        filepath::FilePath,
    },
    testing::{TestRepo, Tree},
};

fn file_entry(contents: &str) -> FileEntry {
    FileEntry::File(vec![BlobId::new(contents.as_bytes())])
}

fn file(path: &str, contents: &str) -> (String, FileEntry) {
    (path.to_string(), file_entry(contents))
}

fn dir(path: &str) -> (String, FileEntry) {
    (path.to_string(), FileEntry::Directory)
}

fn paths(paths: &[&str]) -> HashSet<String> {
    paths.iter().map(|path| path.to_string()).collect()
}

/// Files and folders at three depths, with an empty folder.
fn first_tree() -> Tree {
    Tree::new()
        .file("a.txt", "a")
        .file("b/c.txt", "c")
        .file("b/d/e.txt", "e")
        .dir("b/empty")
}

/// Commits `tree` on `main` and finds the entries at `wanted` in it, sorted by path.
async fn entries_in(tree: &Tree, wanted: &[&str]) -> Result<BTreeMap<String, FileEntry>, anyhow::Error> {
    let mut repo = TestRepo::new().await?;
    let c1 = repo.commit(repo.main, tree).await?;
    let root = repo.root_file_id(c1).await?;
    Ok(find_entries(&mut repo.db, Some(root), &paths(wanted)).await?.into_iter().collect())
}

#[tokio::test]
async fn finds_files_and_folders_at_every_depth() -> Result<(), anyhow::Error> {
    let entries = entries_in(&first_tree(), &["a.txt", "b", "b/c.txt", "b/d", "b/d/e.txt", "b/empty"]).await?;

    assert_eq!(entries, BTreeMap::from([
        file("a.txt", "a"), dir("b"), file("b/c.txt", "c"), dir("b/d"), file("b/d/e.txt", "e"), dir("b/empty"),
    ]));
    Ok(())
}

/// Its folders are read to reach it, but only the paths asked for are given.
#[tokio::test]
async fn a_deep_file_alone_gives_only_the_file() -> Result<(), anyhow::Error> {
    assert_eq!(entries_in(&first_tree(), &["b/d/e.txt"]).await?, BTreeMap::from([file("b/d/e.txt", "e")]));
    Ok(())
}

#[tokio::test]
async fn a_folder_alone_gives_only_the_folder() -> Result<(), anyhow::Error> {
    assert_eq!(entries_in(&first_tree(), &["b"]).await?, BTreeMap::from([dir("b")]));
    Ok(())
}

#[tokio::test]
async fn paths_not_in_the_tree_are_left_out() -> Result<(), anyhow::Error> {
    let entries = entries_in(&first_tree(), &[
        "a.txt",
        "missing.txt",
        "b/missing.txt",
        "missing/c.txt",
        // Under a file
        "a.txt/x",
        // Under an empty folder
        "b/empty/x",
        // Paths are matched exactly, as they're stored
        "A.TXT",
        "b/",
        "/a.txt",
        "./a.txt",
        "b//c.txt",
        "b\\c.txt",
        // The root isn't an entry
        "",
    ]).await?;

    assert_eq!(entries, BTreeMap::from([file("a.txt", "a")]));
    Ok(())
}

#[tokio::test]
async fn no_paths_give_nothing() -> Result<(), anyhow::Error> {
    assert_eq!(entries_in(&first_tree(), &[]).await?, BTreeMap::new());
    Ok(())
}

#[tokio::test]
async fn an_empty_tree_gives_nothing() -> Result<(), anyhow::Error> {
    assert_eq!(entries_in(&Tree::new(), &["a.txt", "b"]).await?, BTreeMap::new());
    Ok(())
}

#[tokio::test]
async fn no_tree_gives_nothing() -> Result<(), anyhow::Error> {
    let mut repo = TestRepo::new().await?;
    repo.commit(repo.main, &first_tree()).await?;

    let entries = find_entries(&mut repo.db, None, &paths(&["a.txt", "b"])).await?;

    assert!(entries.is_empty(), "{entries:?}");
    Ok(())
}

/// A folder `FileId` with nothing in it reads as an empty tree, so a root that doesn't exist does too.
#[tokio::test]
async fn a_missing_root_gives_nothing() -> Result<(), anyhow::Error> {
    let mut repo = TestRepo::new().await?;
    repo.commit(repo.main, &first_tree()).await?;
    let missing = FileId::new(&jiff::Timestamp::now());

    let entries = find_entries(&mut repo.db, Some(missing), &paths(&["a.txt", "b"])).await?;

    assert!(entries.is_empty(), "{entries:?}");
    Ok(())
}

/// Each commit's own entries, whether they changed since or not.
#[tokio::test]
async fn gives_the_entries_of_the_commit_asked_for() -> Result<(), anyhow::Error> {
    let mut repo = TestRepo::new().await?;
    let c1 = repo.commit(repo.main, &first_tree()).await?;
    let c2 = repo.commit(repo.main, &first_tree().file("b/c.txt", "changed").without("a.txt").file("a.txt/x", "x")).await?;
    let (root1, root2) = (repo.root_file_id(c1).await?, repo.root_file_id(c2).await?);
    let wanted = paths(&["a.txt", "b/c.txt", "b/d/e.txt"]);

    let entries1 = find_entries(&mut repo.db, Some(root1), &wanted).await?.into_iter().collect::<BTreeMap<_, _>>();
    let entries2 = find_entries(&mut repo.db, Some(root2), &wanted).await?.into_iter().collect::<BTreeMap<_, _>>();

    assert_eq!(entries1, BTreeMap::from([file("a.txt", "a"), file("b/c.txt", "c"), file("b/d/e.txt", "e")]));
    assert_eq!(entries2, BTreeMap::from([dir("a.txt"), file("b/c.txt", "changed"), file("b/d/e.txt", "e")]));
    Ok(())
}

/// Rows the tree's entries need that are missing. Only the folders above the paths asked for are read, so a broken
/// row anywhere else doesn't matter.
mod errors {
    use super::*;

    /// Commits the first tree, deletes the path or the committed file of `b/d/e.txt`, and finds the entries at
    /// `wanted`, giving the error with that entry's `FileId` replaced by `FILE_ID`.
    async fn with_a_row_missing(wanted: &[&str], delete_path: bool) -> Result<Result<BTreeMap<String, FileEntry>, String>, anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let c1 = repo.commit(repo.main, &first_tree()).await?;
        let root = repo.root_file_id(c1).await?;
        let file_id = repo.file_ids(c1).await?["b/d/e.txt"];
        match delete_path {
            true => FilePath::filter_by_file_id(file_id).delete().exec(&mut repo.db).await?,
            false => CommittedFile::filter_by_file_id(file_id).delete().exec(&mut repo.db).await?,
        }

        Ok(find_entries(&mut repo.db, Some(root), &paths(wanted)).await
            .map(|entries| entries.into_iter().collect())
            .map_err(|err| format!("{err:#}").replace(&format!("{file_id:?}"), "FILE_ID")))
    }

    #[tokio::test]
    async fn an_entry_with_no_path_in_a_folder_read_is_an_error() -> Result<(), anyhow::Error> {
        assert_eq!(with_a_row_missing(&["b/d/e.txt"], true).await?, Err("Path with FILE_ID not found".to_string()));
        // Its folder is read for another path
        assert_eq!(with_a_row_missing(&["b/d/other.txt"], true).await?, Err("Path with FILE_ID not found".to_string()));
        Ok(())
    }

    #[tokio::test]
    async fn an_entry_found_with_no_committed_file_is_an_error() -> Result<(), anyhow::Error> {
        assert_eq!(with_a_row_missing(&["a.txt", "b/d/e.txt"], false).await?, Err("CommittedFile FILE_ID not found".to_string()));
        Ok(())
    }

    #[tokio::test]
    async fn a_broken_entry_in_a_folder_not_read_doesnt_matter() -> Result<(), anyhow::Error> {
        let wanted = ["a.txt", "b/c.txt", "b/d"];
        let expected = BTreeMap::from([file("a.txt", "a"), file("b/c.txt", "c"), dir("b/d")]);
        assert_eq!(with_a_row_missing(&wanted, true).await?, Ok(expected.clone()));
        assert_eq!(with_a_row_missing(&wanted, false).await?, Ok(expected));
        Ok(())
    }

    /// Its folder is read and its path found, but it isn't asked for, so its entry isn't looked up.
    #[tokio::test]
    async fn an_entry_with_no_committed_file_beside_one_asked_for_doesnt_matter() -> Result<(), anyhow::Error> {
        assert_eq!(with_a_row_missing(&["b/d/other.txt"], false).await?, Ok(BTreeMap::new()));
        Ok(())
    }
}
