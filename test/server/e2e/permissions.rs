//! What the server lets each user do: a developer edits and deletes only their own commits and branches, the admin
//! anyone's, and a user whose role lacks a permission is refused what it covers, with nothing changed.

use common::{
    auth::permission::PermissionType,
    client::{
        branch::{branch, branch_from_working_parent, delete_branch, rename_branch},
        commit::{delete_commit, edit_commit_message},
        lock::lock_files,
        merge::merge_from_branch,
        sessionstore::load_session,
        switch::{switch, switch_to_branch_name},
        syncdb::sync_db,
    },
    db::{commit::Commit, onetomany::branchparents::Parent},
    open_db,
    testing::{Tree, rp, workspace::disk_tree as files},
    workspace::op::undo::undo,
};
use reqwest::Method;

use super::harness::{TestServer, active_merge, commit_all, main_branch, pending_paths, working_parent, write_tree};

const FORBIDDEN: &str = "You do not have permission to do that";

fn base_tree() -> Tree {
    Tree::new().file("readme.txt", "Read me").file("art/hero.png", "hero v1")
}

#[tokio::test]
async fn a_developer_edits_and_deletes_only_their_own_commits_and_branches() -> Result<(), anyhow::Error> {
    let server = TestServer::start().await?;
    let admins = server.workspace("admins").await?;
    let main = main_branch(&admins).await?;
    write_tree(&admins, &base_tree())?;
    let base = commit_all(&admins, "Base").await?;
    let fix = branch(&Parent::Commit(base), "fix", &admins).await?;
    let dev = server.add_developer("dev@example.com").await?;
    let theirs = server.workspace_at(&dev.url, "theirs").await?;

    // The admin's commit
    let err = edit_commit_message(&base, "By dev", &theirs).await.expect_err("Edited the admin's commit").to_string();
    assert_eq!(err, FORBIDDEN);
    assert_eq!(server.commit(base).await?.message, "Base");
    std::fs::write(admins.join("later.txt"), "Later")?;
    let later = commit_all(&admins, "Later").await?;
    switch(&Parent::Branch(main), &theirs).await?;
    // The workspace on it is moved off it before the server's asked, and put back when it refuses
    let err = delete_commit(&later, &theirs).await.expect_err("Deleted the admin's commit").to_string();
    assert_eq!(err, FORBIDDEN);
    assert!(server.find_commit(later).await?.is_some(), "The server deleted the admin's commit");
    assert_eq!(working_parent(&theirs).await?, Parent::Commit(later));
    assert_eq!(files(&theirs)?, base_tree().file("later.txt", "Later"));
    assert_eq!(pending_paths(&theirs).await?, Vec::<String>::new());

    // The admin's branch
    let err = rename_branch(&fix, "dev", &theirs).await.expect_err("Renamed the admin's branch").to_string();
    assert_eq!(err, FORBIDDEN);
    let err = delete_branch(&fix, &theirs).await.expect_err("Deleted the admin's branch").to_string();
    assert_eq!(err, FORBIDDEN);
    assert_eq!(server.branch_names().await?, ["main", "main/fix"]);

    // Their own
    std::fs::write(theirs.join("dev.txt"), "By dev")?;
    let by_dev = commit_all(&theirs, "By dev").await?;
    assert_eq!(server.commit(by_dev).await?.user_id, dev.user_id);
    edit_commit_message(&by_dev, "By dev, edited", &theirs).await?;
    assert_eq!(server.commit(by_dev).await?.message, "By dev, edited");
    let devs = branch(&Parent::Commit(later), "dev", &theirs).await?;
    rename_branch(&devs, "dev's", &theirs).await?;
    assert_eq!(server.branch_names().await?, ["main", "main/dev's", "main/fix"]);
    delete_branch(&devs, &theirs).await?;
    delete_commit(&by_dev, &theirs).await?;
    assert_eq!(server.latest_commit(main).await?, Some(later));
    assert_eq!(server.branch_names().await?, ["main", "main/fix"]);
    assert_eq!(files(&theirs)?, base_tree().file("later.txt", "Later"));

    // The admin, anyone's
    std::fs::write(theirs.join("dev.txt"), "By dev again")?;
    let by_dev = commit_all(&theirs, "By dev again").await?;
    let devs = branch(&Parent::Commit(by_dev), "dev", &theirs).await?;
    edit_commit_message(&by_dev, "Edited by the admin", &admins).await?;
    assert_eq!(server.commit(by_dev).await?.message, "Edited by the admin");
    rename_branch(&devs, "renamed by the admin", &admins).await?;
    assert_eq!(server.branch_names().await?, ["main", "main/fix", "main/renamed by the admin"]);
    delete_branch(&devs, &admins).await?;
    delete_commit(&by_dev, &admins).await?;
    assert_eq!(server.latest_commit(main).await?, Some(later));
    assert_eq!(server.branch_names().await?, ["main", "main/fix"]);
    Ok(())
}

#[tokio::test]
async fn a_user_whose_role_lacks_a_permission_is_refused_it() -> Result<(), anyhow::Error> {
    let server = TestServer::start().await?;
    let admins = server.workspace("admins").await?;
    let main = main_branch(&admins).await?;
    server.add_lock_rule("*.png", &[main]).await?;
    write_tree(&admins, &base_tree())?;
    let base = commit_all(&admins, "Base").await?;
    let feature = branch(&Parent::Commit(base), "feature", &admins).await?;
    switch_to_branch_name("main/feature", &admins).await?;
    std::fs::write(admins.join("feature.txt"), "On feature")?;
    let on_feature = commit_all(&admins, "On feature").await?;

    // What making a workspace needs is all they may do
    let role = server.add_role("Viewer", &[PermissionType::DbSync, PermissionType::BlobDownload]).await?;
    let viewer = server.add_user("viewer@example.com", role).await?;
    let theirs = server.workspace_at(&viewer.url, "theirs").await?;
    assert_eq!(files(&theirs)?, base_tree());

    std::fs::write(theirs.join("readme.txt"), "Read me, by the viewer")?;
    let err = commit_all(&theirs, "By the viewer").await.expect_err("Committed without the permission").to_string();
    assert_eq!(err, FORBIDDEN);
    assert_eq!(server.latest_commit(main).await?, Some(base));
    undo(theirs.clone()).await?;

    let err = branch_from_working_parent("mine", &theirs).await.expect_err("Made a branch without the permission").to_string();
    assert_eq!(err, FORBIDDEN);
    let err = lock_files(&theirs, vec![rp("art/hero.png")]).await.expect_err("Locked without the permission").to_string();
    assert_eq!(err, FORBIDDEN);
    let err = merge_from_branch(&"main/feature".to_owned(), &theirs).await.expect_err("Merged without the permission").to_string();
    assert_eq!(err, FORBIDDEN);
    assert_eq!(active_merge(&theirs).await?, None);
    let err = edit_commit_message(&on_feature, "By the viewer", &theirs).await.expect_err("Edited without the permission").to_string();
    assert_eq!(err, FORBIDDEN);
    let err = rename_branch(&feature, "viewer", &theirs).await.expect_err("Renamed without the permission").to_string();
    assert_eq!(err, FORBIDDEN);
    std::fs::write(admins.join("later.txt"), "Later")?;
    let later = commit_all(&admins, "Later").await?;
    let err = delete_commit(&later, &theirs).await.expect_err("Deleted without the permission").to_string();
    assert_eq!(err, FORBIDDEN);

    assert_eq!(server.latest_commit(feature).await?, Some(later));
    assert_eq!(server.commit(on_feature).await?.message, "On feature");
    assert_eq!(server.branch_names().await?, ["main", "main/feature"]);
    assert!(server.locks().await?.is_empty(), "The server took a lock");
    Ok(())
}

/// Someone who loses the permission keeps only what they already have.
#[tokio::test]
async fn syncing_needs_its_own_permission() -> Result<(), anyhow::Error> {
    let server = TestServer::start().await?;
    let admins = server.workspace("admins").await?;
    write_tree(&admins, &base_tree())?;
    commit_all(&admins, "Base").await?;
    let role = server.add_role("Viewer", &[PermissionType::DbSync, PermissionType::BlobDownload]).await?;
    let viewer = server.add_user("viewer@example.com", role).await?;
    let theirs = server.workspace_at(&viewer.url, "theirs").await?;
    let before = Commit::all().exec(&mut open_db(&theirs).await?).await?.len();
    std::fs::write(admins.join("later.txt"), "Later")?;
    commit_all(&admins, "Later").await?;

    // Listing branches and commits isn't enough
    let query = format!("role_id={role}&permission_types[0]=BranchList&permission_types[1]=CommitList&permission_types[2]=BlobDownload");
    server.call::<serde_json::Value>(&server.url, Method::PATCH, &["roles", ""], &query, None).await?;

    let err = server.workspace_at(&viewer.url, "refused").await.expect_err("Made a workspace without the permission");
    assert!(format!("{err:#}").contains(FORBIDDEN), "{err:#}");
    let session = load_session(&viewer.url).await?.expect("the viewer is signed in");
    let err = sync_db(&viewer.url, &session.access_token, &theirs).await.expect_err("Synced without the permission").to_string();
    assert_eq!(err, FORBIDDEN);
    assert_eq!(Commit::all().exec(&mut open_db(&theirs).await?).await?.len(), before);
    Ok(())
}
