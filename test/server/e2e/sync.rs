//! Commits made in one workspace, reaching the server and the other workspaces: a workspace made afterwards, and one
//! that switches to the branch they're on.

use common::{client::switch::switch, db::onetomany::branchparents::Parent, testing::{Tree, workspace::disk_tree as files}};

use super::harness::{TestServer, commit_all, main_branch, working_parent, write_tree};

/// `len` bytes that don't repeat in any way the content-defined chunking would find, so a file of them is split into
/// many blobs, each different.
fn noise(len: usize, seed: u64) -> Vec<u8> {
    let mut state = seed;
    (0..len).map(|_| {
        // xorshift64
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state >> 56) as u8
    }).collect()
}

/// Files and folders of each kind a commit holds: nested folders, an empty folder, an empty file, two files with the
/// same contents, bytes that aren't text, and a file of several megabytes, which is sent as many blobs.
fn mixed_tree() -> Tree {
    Tree::new()
        .file("readme.txt", "Read me")
        .file("src/main.rs", "fn main() {}")
        .file("src/lib/deep/nested.rs", "// deep")
        .file("copy/one.txt", "the same contents")
        .file("copy/two.txt", "the same contents")
        .file("empty.txt", "")
        .file("bytes.bin", (0..=255).collect::<Vec<u8>>())
        .file("assets/large.bin", noise(3 * 1024 * 1024 + 17, 0x9E37_79B9_7F4A_7C15))
        .dir("empty folder")
}

#[tokio::test]
async fn a_workspace_from_a_new_server_has_no_files() -> Result<(), anyhow::Error> {
    let server = TestServer::start().await?;
    let ws = server.workspace("ws").await?;

    let main = main_branch(&ws).await?;
    assert_eq!(files(&ws)?, Tree::new());
    assert_eq!(working_parent(&ws).await?, Parent::Branch(main));
    assert_eq!(server.latest_commit(main).await?, None);
    Ok(())
}

#[tokio::test]
async fn a_commit_reaches_a_workspace_made_after_it() -> Result<(), anyhow::Error> {
    let server = TestServer::start().await?;
    let first = server.workspace("first").await?;
    let main = main_branch(&first).await?;
    let tree = mixed_tree();
    write_tree(&first, &tree)?;

    let commit_id = commit_all(&first, "Everything").await?;

    assert_eq!(server.latest_commit(main).await?, Some(commit_id), "The server's main doesn't end with the commit");
    assert_eq!(working_parent(&first).await?, Parent::Commit(commit_id));
    assert_eq!(files(&first)?, tree, "Committing changed the files");

    // Made from the server alone: its files can only have come from the commit's blobs there.
    let second = server.workspace("second").await?;
    assert_eq!(working_parent(&second).await?, Parent::Commit(commit_id));
    assert_eq!(files(&second)?, tree);
    Ok(())
}

#[tokio::test]
async fn a_workspace_switching_to_main_gets_the_commits_made_since() -> Result<(), anyhow::Error> {
    let server = TestServer::start().await?;
    let first = server.workspace("first").await?;
    let second = server.workspace("second").await?;
    let main = main_branch(&first).await?;
    let tree = mixed_tree();
    write_tree(&first, &tree)?;
    let first_commit = commit_all(&first, "Everything").await?;

    switch(&Parent::Branch(main), &second).await?;
    assert_eq!(working_parent(&second).await?, Parent::Commit(first_commit));
    assert_eq!(files(&second)?, tree);

    // Changes of each kind, the other way
    std::fs::write(second.join("readme.txt"), "Read me again")?;
    std::fs::remove_file(second.join("copy/two.txt"))?;
    std::fs::remove_dir_all(second.join("src/lib"))?;
    std::fs::rename(second.join("bytes.bin"), second.join("assets/bytes.bin"))?;
    std::fs::write(second.join("new.txt"), "New")?;
    std::fs::write(second.join("assets/large.bin"), noise(1024 * 1024, 7))?;
    let expected = tree
        .file("readme.txt", "Read me again")
        .without("copy/two.txt")
        .without("src/lib")
        .without("bytes.bin")
        .file("assets/bytes.bin", (0..=255).collect::<Vec<u8>>())
        .file("new.txt", "New")
        .file("assets/large.bin", noise(1024 * 1024, 7));
    let second_commit = commit_all(&second, "Changes").await?;
    assert_eq!(server.latest_commit(main).await?, Some(second_commit));
    assert_eq!(files(&second)?, expected, "Committing changed the files");

    switch(&Parent::Branch(main), &first).await?;
    assert_eq!(working_parent(&first).await?, Parent::Commit(second_commit));
    assert_eq!(files(&first)?, expected);

    let third = server.workspace("third").await?;
    assert_eq!(files(&third)?, expected);
    Ok(())
}
