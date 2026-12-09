//! `add_writes`, which lists an entry to write and, for a folder, everything under it. `find_diffs` uses it for what
//! was added, `undo` to put back what a pending change replaced, and `merge` to put back what a merge changed.

use super::*;
use crate::{db::blob::BlobId, testing::{TestRepo, Tree, sorted}};

fn file_entry(contents: &str) -> FileEntry {
    FileEntry::File(vec![BlobId::new(contents.as_bytes())])
}

fn file(path: &str, contents: &str) -> (String, FileEntry) {
    (path.to_string(), file_entry(contents))
}

fn dir(path: &str) -> (String, FileEntry) {
    (path.to_string(), FileEntry::Directory)
}

fn by_path(writes: &[(String, FileEntry)]) -> Vec<(&str, &FileEntry)> {
    let mut writes = writes.iter().map(|(path, entry)| (path.as_str(), entry)).collect::<Vec<_>>();
    writes.sort_by_key(|(path, _)| *path);
    writes
}

/// Files and folders at three depths, with an empty folder.
fn first_tree() -> Tree {
    Tree::new()
        .file("a.txt", "a")
        .file("b/c.txt", "c")
        .file("b/d/e.txt", "e")
        .dir("b/empty")
}

/// A repository with [`first_tree`] committed, and the `FileId`s of its entries.
async fn repo() -> Result<(TestRepo, BTreeMap<String, FileId>), anyhow::Error> {
    let mut repo = TestRepo::new().await?;
    let c1 = repo.commit(repo.main, &first_tree()).await?;
    let file_ids = repo.file_ids(c1).await?;
    Ok((repo, file_ids))
}

/// A file is written as given: nothing is read for it.
#[tokio::test]
async fn a_file_is_written_as_given() -> Result<(), anyhow::Error> {
    let mut repo = TestRepo::new().await?;
    let no_rows = FileId::new(&jiff::Timestamp::now());
    let mut write = vec![];

    add_writes(&mut repo.db, &mut write, "x.txt".to_string(), &no_rows, file_entry("x")).await?;

    assert_eq!(write, vec![file("x.txt", "x")]);
    Ok(())
}

#[tokio::test]
async fn a_folder_comes_first_then_everything_under_it() -> Result<(), anyhow::Error> {
    let (mut repo, file_ids) = repo().await?;
    let mut write = vec![];

    add_writes(&mut repo.db, &mut write, "b".to_string(), &file_ids["b"], FileEntry::Directory).await?;

    assert_eq!(write[0], dir("b"));
    assert_eq!(by_path(&write[1..]), by_path(&[file("b/c.txt", "c"), dir("b/d"), file("b/d/e.txt", "e"), dir("b/empty")]));
    Ok(())
}

#[tokio::test]
async fn an_empty_folder_is_written_alone() -> Result<(), anyhow::Error> {
    let (mut repo, file_ids) = repo().await?;
    let mut write = vec![];

    add_writes(&mut repo.db, &mut write, "b/empty".to_string(), &file_ids["b/empty"], FileEntry::Directory).await?;

    assert_eq!(write, vec![dir("b/empty")]);
    Ok(())
}

/// Only the folder itself goes at the path given. What's under it keeps the path it was committed at, so a caller
/// putting the folder somewhere else (`undo`, for a renamed folder) moves those paths itself.
#[tokio::test]
async fn whats_under_a_folder_keeps_its_committed_path() -> Result<(), anyhow::Error> {
    let (mut repo, file_ids) = repo().await?;
    let mut write = vec![];

    add_writes(&mut repo.db, &mut write, "moved".to_string(), &file_ids["b/d"], FileEntry::Directory).await?;

    assert_eq!(write, vec![dir("moved"), file("b/d/e.txt", "e")]);
    Ok(())
}

/// Whether to look under it goes by the entry given, not the committed one.
#[tokio::test]
async fn a_folder_given_as_a_file_is_written_alone() -> Result<(), anyhow::Error> {
    let (mut repo, file_ids) = repo().await?;
    let mut write = vec![];

    add_writes(&mut repo.db, &mut write, "b".to_string(), &file_ids["b"], file_entry("b")).await?;

    assert_eq!(write, vec![file("b", "b")]);
    Ok(())
}

#[tokio::test]
async fn adds_to_what_the_list_already_holds() -> Result<(), anyhow::Error> {
    let (mut repo, file_ids) = repo().await?;
    let mut write = vec![dir("earlier")];

    add_writes(&mut repo.db, &mut write, "b/d".to_string(), &file_ids["b/d"], FileEntry::Directory).await?;

    assert_eq!(write, vec![dir("earlier"), dir("b/d"), file("b/d/e.txt", "e")]);
    Ok(())
}

/// Every folder is read with each of its descendants once.
#[tokio::test]
async fn each_descendant_is_written_once() -> Result<(), anyhow::Error> {
    let tree = (0..5).fold(Tree::new(), |tree, i| tree.file(&format!("x/{i}/f.txt"), "f").file(&format!("x/{i}/g/h.txt"), "h"));
    let mut repo = TestRepo::new().await?;
    let c1 = repo.commit(repo.main, &tree).await?;
    let file_ids = repo.file_ids(c1).await?;
    let mut write = vec![];

    add_writes(&mut repo.db, &mut write, "x".to_string(), &file_ids["x"], FileEntry::Directory).await?;

    assert_eq!(sorted(write.into_iter().map(|(path, _)| path)), tree.paths().map(str::to_string).collect::<Vec<_>>());
    Ok(())
}

/// The rows are read through the descendants' relations, so the errors are the database's own, which don't say
/// which entry it was.
mod errors {
    use super::*;

    /// Deletes the path or the committed file of `b/d/e.txt` and writes `b`, giving the error with that entry's
    /// `FileId` replaced by `FILE_ID`.
    async fn missing_row(delete_path: bool) -> Result<String, anyhow::Error> {
        let (mut repo, file_ids) = repo().await?;
        let file_id = file_ids["b/d/e.txt"];
        match delete_path {
            true => FilePath::filter_by_file_id(file_id).delete().exec(&mut repo.db).await?,
            false => CommittedFile::filter_by_file_id(file_id).delete().exec(&mut repo.db).await?,
        }

        let mut write = vec![];
        let err = add_writes(&mut repo.db, &mut write, "b".to_string(), &file_ids["b"], FileEntry::Directory).await
            .expect_err("wrote a folder with a row missing");
        Ok(format!("{err:#}").replace(&format!("{file_id:?}"), "FILE_ID"))
    }

    #[tokio::test]
    async fn a_descendant_with_no_path_is_an_error() -> Result<(), anyhow::Error> {
        assert_eq!(missing_row(true).await?, "record not found: FilePath");
        Ok(())
    }

    #[tokio::test]
    async fn a_descendant_with_no_committed_file_is_an_error() -> Result<(), anyhow::Error> {
        assert_eq!(missing_row(false).await?, "record not found: CommittedFile");
        Ok(())
    }
}
