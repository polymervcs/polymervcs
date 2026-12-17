//! Branches made, renamed and switched between through the server: a branch from the latest commit and from an older
//! one, commits on it reaching only it, and another workspace finding it by its full name, also once it's renamed.

use common::{
    client::{
        branch::{branch, branch_from_working_parent, rename_branch_name},
        findbranches::find_branches,
        switch::{switch, switch_to_branch_name},
    },
    db::onetomany::branchparents::Parent,
    testing::{Tree, sorted, workspace::disk_tree as files},
};

use super::harness::{TestServer, branch_named, commit_all, main_branch, working_parent, write_tree};

/// What `main` starts with: files in nested folders and an empty folder.
fn base_tree() -> Tree {
    Tree::new()
        .file("readme.txt", "Read me")
        .file("src/main.rs", "fn main() {}")
        .file("src/lib/util.rs", "// util")
        .file("notes", "a file, which a branch makes a folder")
        .dir("empty folder")
}

#[tokio::test]
async fn a_branch_from_the_latest_commit_is_switched_to_and_committed_on() -> Result<(), anyhow::Error> {
    let server = TestServer::start().await?;
    let first = server.workspace("first").await?;
    let main = main_branch(&first).await?;
    write_tree(&first, &base_tree())?;
    let base = commit_all(&first, "Base").await?;

    branch_from_working_parent("feature", &first).await?;
    let feature = branch_named(&first, "feature").await?;
    assert_eq!(server.latest_commit(feature).await?, None, "A new branch has no commits");

    // A branch with no commits works from the commit it was made from
    switch_to_branch_name("main/feature", &first).await?;
    assert_eq!(working_parent(&first).await?, Parent::Branch(feature));
    assert_eq!(files(&first)?, base_tree());

    std::fs::write(first.join("readme.txt"), "Read me on feature")?;
    std::fs::remove_file(first.join("src/lib/util.rs"))?;
    std::fs::remove_file(first.join("notes"))?;
    std::fs::create_dir(first.join("notes"))?;
    std::fs::write(first.join("notes/today.txt"), "A folder now")?;
    std::fs::remove_dir(first.join("empty folder"))?;
    std::fs::write(first.join("feature.txt"), "Only on feature")?;
    let feature_tree = base_tree()
        .file("readme.txt", "Read me on feature")
        .without("src/lib/util.rs")
        .dir("src/lib")
        .without("notes")
        .file("notes/today.txt", "A folder now")
        .without("empty folder")
        .file("feature.txt", "Only on feature");
    let on_feature = commit_all(&first, "On feature").await?;

    assert_eq!(server.latest_commit(feature).await?, Some(on_feature));
    assert_eq!(server.latest_commit(main).await?, Some(base), "A commit on the branch reached main");
    assert_eq!(server.commit(on_feature).await?.parent_commit_id, Some(base));
    assert_eq!(files(&first)?, feature_tree);

    // Each way: a folder becomes a file again, and the empty folder comes back
    switch_to_branch_name("main", &first).await?;
    assert_eq!(working_parent(&first).await?, Parent::Commit(base));
    assert_eq!(files(&first)?, base_tree());
    switch_to_branch_name("main/feature", &first).await?;
    assert_eq!(working_parent(&first).await?, Parent::Commit(on_feature));
    assert_eq!(files(&first)?, feature_tree);

    // Made afterwards, it starts on main and finds the branch through the server
    let second = server.workspace("second").await?;
    assert_eq!(working_parent(&second).await?, Parent::Commit(base));
    assert_eq!(files(&second)?, base_tree());
    switch_to_branch_name("main/feature", &second).await?;
    assert_eq!(working_parent(&second).await?, Parent::Commit(on_feature));
    assert_eq!(files(&second)?, feature_tree);
    switch(&Parent::Branch(main), &second).await?;
    assert_eq!(files(&second)?, base_tree());
    Ok(())
}

#[tokio::test]
async fn a_branch_from_an_older_commit_starts_from_its_files() -> Result<(), anyhow::Error> {
    let server = TestServer::start().await?;
    let first = server.workspace("first").await?;
    let main = main_branch(&first).await?;
    write_tree(&first, &base_tree())?;
    let base = commit_all(&first, "Base").await?;
    std::fs::write(first.join("readme.txt"), "Read me later")?;
    std::fs::write(first.join("later.txt"), "Later")?;
    let later_tree = base_tree().file("readme.txt", "Read me later").file("later.txt", "Later");
    let later = commit_all(&first, "Later").await?;

    // Named after the branch the commit is on
    let fix = branch(&Parent::Commit(base), "fix", &first).await?;
    switch_to_branch_name("main/fix", &first).await?;
    assert_eq!(working_parent(&first).await?, Parent::Branch(fix));
    assert_eq!(files(&first)?, base_tree());

    std::fs::write(first.join("src/main.rs"), "fn main() { fixed() }")?;
    let fix_tree = base_tree().file("src/main.rs", "fn main() { fixed() }");
    let fixed = commit_all(&first, "Fixed").await?;
    assert_eq!(server.latest_commit(fix).await?, Some(fixed));
    assert_eq!(server.latest_commit(main).await?, Some(later), "A commit on the branch reached main");
    assert_eq!(server.commit(fixed).await?.parent_commit_id, Some(base));

    let second = server.workspace("second").await?;
    assert_eq!(files(&second)?, later_tree);
    switch_to_branch_name("main/fix", &second).await?;
    assert_eq!(working_parent(&second).await?, Parent::Commit(fixed));
    assert_eq!(files(&second)?, fix_tree);
    switch(&Parent::Branch(main), &second).await?;
    assert_eq!(working_parent(&second).await?, Parent::Commit(later));
    assert_eq!(files(&second)?, later_tree);
    Ok(())
}

#[tokio::test]
async fn a_renamed_branch_is_found_by_its_new_name_in_another_workspace() -> Result<(), anyhow::Error> {
    let server = TestServer::start().await?;
    let first = server.workspace("first").await?;
    write_tree(&first, &base_tree())?;
    let base = commit_all(&first, "Base").await?;
    let topic = branch(&Parent::Commit(base), "topic", &first).await?;

    let second = server.workspace("second").await?;
    switch_to_branch_name("main/topic", &second).await?;
    std::fs::write(second.join("topic.txt"), "On topic")?;
    let on_topic = commit_all(&second, "On topic").await?;
    // A branch of a branch, named after both
    branch_from_working_parent("sub", &second).await?;
    let sub = branch_named(&second, "sub").await?;

    rename_branch_name("main/topic", "renamed", &first).await?;

    // Switching syncs first, so the other workspace finds only the new name
    let err = switch_to_branch_name("main/topic", &second).await.expect_err("Switched to the old name").to_string();
    assert_eq!(err, "Branch main/topic not found");
    switch_to_branch_name("main/renamed", &second).await?;
    assert_eq!(working_parent(&second).await?, Parent::Commit(on_topic));
    assert_eq!(files(&second)?, base_tree().file("topic.txt", "On topic"));
    assert_eq!(server.latest_commit(topic).await?, Some(on_topic));

    switch_to_branch_name("main/renamed/sub", &first).await?;
    assert_eq!(working_parent(&first).await?, Parent::Branch(sub));
    assert_eq!(files(&first)?, base_tree().file("topic.txt", "On topic"));
    Ok(())
}

#[tokio::test]
async fn the_server_refuses_a_branch_name_it_cant_take() -> Result<(), anyhow::Error> {
    let server = TestServer::start().await?;
    let first = server.workspace("first").await?;
    write_tree(&first, &base_tree())?;
    let base = commit_all(&first, "Base").await?;
    std::fs::write(first.join("later.txt"), "Later")?;
    let later = commit_all(&first, "Later").await?;
    branch(&Parent::Commit(base), "fix", &first).await?;

    // The same name under the same branch, even from another of its commits, would give two branches one full name
    let err = branch(&Parent::Commit(later), "fix", &first).await.expect_err("Made a second main/fix").to_string();
    assert!(err.contains("A branch with that name already exists under this parent"), "{err}");
    let err = branch(&Parent::Commit(later), "a/b", &first).await.expect_err("Made a branch with / in its name").to_string();
    assert!(err.contains("Branch names can't contain /"), "{err}");
    let err = branch(&Parent::Commit(later), "", &first).await.expect_err("Made a branch with no name").to_string();
    assert!(err.contains("Enter a branch name"), "{err}");

    let names = find_branches(&first).await?.into_iter().map(|branch| branch.name);
    assert_eq!(sorted(names), ["fix", "main"]);

    // The name is free under another branch
    let fix = branch_named(&first, "fix").await?;
    switch(&Parent::Branch(fix), &first).await?;
    branch_from_working_parent("fix", &first).await?;
    switch_to_branch_name("main/fix/fix", &first).await?;
    assert_eq!(files(&first)?, base_tree());
    Ok(())
}
