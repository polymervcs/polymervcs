//! `find_all_entries`, everything in a tree: the server uses it to list the files and folders of one commit.

use std::collections::BTreeMap;

use common::{
    db::{
        blob::BlobId,
        commit::CommitId,
        committedfile::CommittedFile,
        diff::find_all_entries,
        file::FileEntry,
    },
    paths::RepoPath,
    testing::{TestRepo, Tree, rp},
};

fn file(path: &str, contents: &str) -> (RepoPath, FileEntry) {
    (rp(path), FileEntry::File(vec![BlobId::new(contents.as_bytes())]))
}

fn dir(path: &str) -> (RepoPath, FileEntry) {
    (rp(path), FileEntry::Directory)
}

/// Files and folders at three depths, with an empty folder.
fn first_tree() -> Tree {
    Tree::new()
        .file("a.txt", "a")
        .file("b/c.txt", "c")
        .file("b/d/e.txt", "e")
        .dir("b/empty")
}

async fn entries_of(repo: &mut TestRepo, commit_id: CommitId) -> Result<BTreeMap<RepoPath, FileEntry>, anyhow::Error> {
    let root = repo.root_file_id(commit_id).await?;
    find_all_entries(&mut repo.db, root).await
}

/// The root folder isn't one of them.
#[tokio::test]
async fn finds_files_and_folders_at_every_depth() -> Result<(), anyhow::Error> {
    let mut repo = TestRepo::new().await?;
    let c1 = repo.commit(repo.main, &first_tree()).await?;

    assert_eq!(entries_of(&mut repo, c1).await?, BTreeMap::from([
        file("a.txt", "a"), dir("b"), file("b/c.txt", "c"), dir("b/d"), file("b/d/e.txt", "e"), dir("b/empty"),
    ]));
    Ok(())
}

#[tokio::test]
async fn an_empty_tree_gives_nothing() -> Result<(), anyhow::Error> {
    let mut repo = TestRepo::new().await?;
    let c1 = repo.commit(repo.main, &Tree::new()).await?;

    assert_eq!(entries_of(&mut repo, c1).await?, BTreeMap::new());
    Ok(())
}

/// Each commit's own entries, whether they changed since or not.
#[tokio::test]
async fn gives_the_entries_of_the_commit_asked_for() -> Result<(), anyhow::Error> {
    let mut repo = TestRepo::new().await?;
    let c1 = repo.commit(repo.main, &first_tree()).await?;
    let c2 = repo.commit(repo.main, &Tree::new().file("a.txt/x", "x").file("b/c.txt", "changed").file("b/d/e.txt", "e")).await?;

    assert_eq!(entries_of(&mut repo, c1).await?, BTreeMap::from([
        file("a.txt", "a"), dir("b"), file("b/c.txt", "c"), dir("b/d"), file("b/d/e.txt", "e"), dir("b/empty"),
    ]));
    assert_eq!(entries_of(&mut repo, c2).await?, BTreeMap::from([
        dir("a.txt"), file("a.txt/x", "x"), dir("b"), file("b/c.txt", "changed"), dir("b/d"), file("b/d/e.txt", "e"),
    ]));
    Ok(())
}

/// Rather than a list that seems whole.
#[tokio::test]
async fn an_entry_with_no_committed_file_is_an_error() -> Result<(), anyhow::Error> {
    let mut repo = TestRepo::new().await?;
    let c1 = repo.commit(repo.main, &first_tree()).await?;
    let file_id = repo.file_ids(c1).await?["b/d/e.txt"];
    CommittedFile::filter_by_file_id(file_id).delete().exec(&mut repo.db).await?;

    let err = entries_of(&mut repo, c1).await.expect_err("listed a tree with a row missing");
    assert_eq!(format!("{err:#}"), format!("CommittedFile {file_id:?} not found"));
    Ok(())
}
