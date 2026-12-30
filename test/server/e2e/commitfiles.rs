//! What the server says of one commit, to a client with no workspace, like a build that was told of the commit: the files
//! it has, whose blobs can then be downloaded, and what it changed.

use std::collections::HashMap;

use anyhow::Context;
use bytes::BytesMut;
use common::{
    auth::permission::PermissionType,
    client::{
        branch::branch,
        commit::delete_commit,
        merge::{apply_merge, merge_from_branch},
        sessionstore::load_session,
        switch::switch_to_branch_name,
    },
    clientargs::CommitEntry,
    db::{blob::{Blob, BlobId}, commit::CommitId, file::FileEntry, onetomany::branchparents::Parent},
    testing::{Tree, rp},
    workspace::op::renamefile::rename_file,
};
use reqwest::{Method, StatusCode};
use serde_json::{Value, json};

use super::{accessdenied::assert_denied, events::listening, harness::{TestServer, commit_all, write_tree}};
use crate::events::operation::Operation;

/// The JSON the server answers `GET /api/v1/commit/<commit_id>/<list>` with.
async fn get(server: &TestServer, commit_id: CommitId, list: &str) -> Result<Value, anyhow::Error> {
    server.call(&server.url, Method::GET, &["commit", &commit_id.to_string(), list], "", None).await
}

/// The JSON of an entry of a small file, which is one blob, sent as its 32 bytes.
fn file(path: &[&str], contents: &str) -> Value {
    json!({ "path": path, "entry": { "File": [BlobId::new(contents.as_bytes())] } })
}

fn dir(path: &[&str]) -> Value {
    json!({ "path": path, "entry": "Directory" })
}

/// The JSON of a change `commit_id` made, at `revision`.
fn change(commit_id: CommitId, revision: u64, path: &[&str], change_type: Value, is_dir: bool) -> Value {
    json!({ "commit_id": commit_id, "path": path, "change_type": change_type, "is_dir": is_dir, "revision": revision })
}

fn base_tree() -> Tree {
    Tree::new()
        .file("readme.txt", "Read me")
        .file("src/main.rs", "fn main() {}")
        .file("src/old.rs", "// old")
        .file("notes/todo.txt", "To do")
        .dir("empty")
}

#[tokio::test]
async fn a_commits_files_are_its_own_whatever_came_after_it() -> Result<(), anyhow::Error> {
    let server = TestServer::start().await?;
    let ws = server.workspace("ws").await?;
    write_tree(&ws, &base_tree())?;
    let base = commit_all(&ws, "Base").await?;
    std::fs::write(ws.join("readme.txt"), "Read me again")?;
    std::fs::remove_dir_all(ws.join("notes"))?;
    let later = commit_all(&ws, "Later").await?;

    // In order of their paths
    assert_eq!(get(&server, base, "files").await?, json!([
        dir(&["empty"]),
        dir(&["notes"]),
        file(&["notes", "todo.txt"], "To do"),
        file(&["readme.txt"], "Read me"),
        dir(&["src"]),
        file(&["src", "main.rs"], "fn main() {}"),
        file(&["src", "old.rs"], "// old"),
    ]));
    assert_eq!(get(&server, later, "files").await?, json!([
        dir(&["empty"]),
        file(&["readme.txt"], "Read me again"),
        dir(&["src"]),
        file(&["src", "main.rs"], "fn main() {}"),
        file(&["src", "old.rs"], "// old"),
    ]));
    Ok(())
}

/// The blob IDs are given as `/api/v1/blobs` takes them, and in the order that makes up the file.
#[tokio::test]
async fn a_file_can_be_put_together_from_its_blobs() -> Result<(), anyhow::Error> {
    let server = TestServer::start().await?;
    let ws = server.workspace("ws").await?;
    // Counting up, so that no two parts of it are the same
    let contents = (0..1024 * 1024_u32).flat_map(u32::to_le_bytes).collect::<Vec<_>>();
    std::fs::write(ws.join("large.bin"), &contents)?;
    let commit_id = commit_all(&ws, "Large").await?;

    let files = get(&server, commit_id, "files").await?;
    let blob_ids = &files[0]["entry"]["File"];
    let session = load_session(&server.url).await?.context("The admin isn't signed in")?;
    let response = reqwest::Client::new()
        .post(server.url.extend(["api", "v1", "blobs"])?.extended_server_url)
        .bearer_auth(&session.access_token)
        .json(&json!({ "blob_ids": blob_ids }))
        .send().await?
        .error_for_status()?;
    let mut frames = BytesMut::from(response.bytes().await?);
    let mut blobs = HashMap::new();
    while let Some(blob) = Blob::decode_frame(&mut frames)? {
        blobs.insert(blob.blob_id, blob.bytes);
    }

    let blob_ids: Vec<BlobId> = serde_json::from_value(blob_ids.clone())?;
    assert!(blob_ids.len() > 1, "The file is one blob, so has no order to check");
    let downloaded = blob_ids.iter().flat_map(|blob_id| blobs[blob_id].clone()).collect::<Vec<_>>();
    assert!(downloaded == contents, "The blobs don't make up the file");
    Ok(())
}

#[tokio::test]
async fn a_commits_changes_are_from_the_commit_before_it() -> Result<(), anyhow::Error> {
    let server = TestServer::start().await?;
    let ws = server.workspace("ws").await?;
    write_tree(&ws, &Tree::new().file("a.txt", "a").file("b.txt", "b").file("c.txt", "c").file("d/e.txt", "e"))?;
    let first = commit_all(&ws, "First").await?;
    std::fs::write(ws.join("a.txt"), "a, changed")?;
    std::fs::remove_file(ws.join("b.txt"))?;
    std::fs::rename(ws.join("c.txt"), ws.join("moved.txt"))?;
    rename_file(&ws, &rp("c.txt"), rp("moved.txt")).await?;
    std::fs::create_dir(ws.join("new"))?;
    std::fs::write(ws.join("new/n.txt"), "n")?;
    let second = commit_all(&ws, "Second").await?;

    let revision = server.commit(first).await?.revision;
    assert_eq!(get(&server, first, "changes").await?, json!([
        change(first, revision, &["a.txt"], json!("Added"), false),
        change(first, revision, &["b.txt"], json!("Added"), false),
        change(first, revision, &["c.txt"], json!("Added"), false),
        change(first, revision, &["d"], json!("Added"), true),
        change(first, revision, &["d", "e.txt"], json!("Added"), false),
    ]));
    let revision = server.commit(second).await?.revision;
    assert_eq!(get(&server, second, "changes").await?, json!([
        change(second, revision, &["a.txt"], json!("Changed"), false),
        change(second, revision, &["b.txt"], json!("Deleted"), false),
        change(second, revision, &["moved.txt"], json!({ "Renamed": { "renamed_from": ["c.txt"] } }), false),
        change(second, revision, &["new"], json!("Added"), true),
        change(second, revision, &["new", "n.txt"], json!("Added"), false),
    ]));
    Ok(())
}

/// Not only what was changed while merging, so whoever's told of a merge finds out what reached its branch.
#[tokio::test]
async fn a_merges_changes_are_all_it_brought_to_its_branch() -> Result<(), anyhow::Error> {
    let server = TestServer::start().await?;
    let ws = server.workspace("ws").await?;
    write_tree(&ws, &base_tree())?;
    let base = commit_all(&ws, "Base").await?;
    branch(&Parent::Commit(base), "feature", &ws).await?;
    std::fs::write(ws.join("main.txt"), "On main")?;
    commit_all(&ws, "On main").await?;
    switch_to_branch_name("main/feature", &ws).await?;
    std::fs::write(ws.join("feature.txt"), "On feature")?;
    commit_all(&ws, "On feature").await?;
    switch_to_branch_name("main", &ws).await?;
    merge_from_branch(&"main/feature".to_owned(), &ws).await?;
    apply_merge(&ws).await?;
    let merge = commit_all(&ws, "Merged").await?;

    let revision = server.commit(merge).await?.revision;
    assert_eq!(get(&server, merge, "changes").await?, json!([change(merge, revision, &["feature.txt"], json!("Added"), false)]));
    let files: Vec<CommitEntry> = serde_json::from_value(get(&server, merge, "files").await?)?;
    for path in ["main.txt", "feature.txt", "readme.txt"] {
        assert!(files.iter().any(|file| file.path == path && matches!(file.entry, FileEntry::File(_))), "{path} isn't in {files:?}");
    }
    Ok(())
}

/// Rather than a commit with no files, or one that changed nothing.
#[tokio::test]
async fn a_commit_there_isnt_is_not_found() -> Result<(), anyhow::Error> {
    let server = TestServer::start().await?;
    let ws = server.workspace("ws").await?;
    write_tree(&ws, &base_tree())?;
    commit_all(&ws, "Base").await?;
    std::fs::write(ws.join("later.txt"), "Later")?;
    let deleted = commit_all(&ws, "Later").await?;
    delete_commit(&deleted, &ws).await?;

    for commit_id in [deleted, CommitId(999)] {
        for list in ["files", "changes"] {
            let (status, text) = server.send(Method::GET, &["commit", &commit_id.to_string(), list]).await?;
            assert_eq!(status, StatusCode::NOT_FOUND, "{list} of {commit_id}: {text}");
            assert!(text.contains("That commit doesn't exist"), "{list} of {commit_id}: {text}");
        }
    }
    Ok(())
}

#[tokio::test]
async fn listing_a_commit_needs_the_permission() -> Result<(), anyhow::Error> {
    let server = TestServer::start().await?;
    let ws = server.workspace("ws").await?;
    write_tree(&ws, &base_tree())?;
    let base = commit_all(&ws, "Base").await?.to_string();

    // Every other permission a build would have
    let role = server.add_role("Downloader", &[PermissionType::BranchList, PermissionType::BlobDownload]).await?;
    let downloader = server.add_user("downloader@example.com", role).await?;
    let (response, events) = listening(&server, server.send_json(&downloader.url, Method::GET, &["commit", &base, "files"], None)).await;
    let (status, text) = response?;
    assert_eq!(status, StatusCode::FORBIDDEN, "{text}");
    assert!(!text.contains("readme.txt"), "{text}");
    assert_denied(&events, downloader.user_id, Operation::ListCommits, &[PermissionType::CommitList]);
    let (status, text) = server.send_json(&downloader.url, Method::GET, &["commit", &base, "changes"], None).await?;
    assert_eq!(status, StatusCode::FORBIDDEN, "{text}");
    // Without the permission, it isn't said whether there's such a commit
    let (status, text) = server.send_json(&downloader.url, Method::GET, &["commit", "999", "files"], None).await?;
    assert_eq!(status, StatusCode::FORBIDDEN, "{text}");

    // Nor for someone who isn't signed in
    for list in ["files", "changes"] {
        let url = server.url.extend(["api", "v1", "commit", &base, list])?.extended_server_url;
        assert!(!reqwest::get(&url).await?.status().is_success(), "{list} was given to someone who isn't signed in");
        let status = reqwest::Client::new().get(&url).bearer_auth("nobody").send().await?.status();
        assert_eq!(status, StatusCode::UNAUTHORIZED, "{list}");
    }
    Ok(())
}

#[tokio::test]
async fn the_permission_alone_lists_a_commit() -> Result<(), anyhow::Error> {
    let server = TestServer::start().await?;
    let ws = server.workspace("ws").await?;
    write_tree(&ws, &base_tree())?;
    let base = commit_all(&ws, "Base").await?;
    let role = server.add_role("Lister", &[PermissionType::CommitList]).await?;
    let lister = server.add_user("lister@example.com", role).await?;

    for list in ["files", "changes"] {
        let listed: Value = server.call(&lister.url, Method::GET, &["commit", &base.to_string(), list], "", None).await?;
        assert_eq!(listed, get(&server, base, list).await?);
    }
    Ok(())
}
