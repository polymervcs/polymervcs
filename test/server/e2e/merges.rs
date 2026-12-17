//! Merges through the server: a branch's commits merged into `main` from another workspace, applied and committed,
//! with conflicts resolved each way, and a merge of two names some systems read as one, checked in a workspace made
//! afterwards. The workspace merging didn't make the branch's commits, so their files come from the server.

use std::path::{Path, PathBuf};

use common::{
    client::{
        branch::branch,
        merge::{apply_merge, merge_from_branch, resolve_conflict_with_merge_tool_output, resolve_conflicts, run_merge_tool},
        switch::switch_to_branch_name,
    },
    db::{commit::CommitId, onetomany::branchparents::Parent, op::merge::{ConflictKind, ConflictResolution}},
    localconfig::localconfig::LocalConfig,
    testing::{FakeTool, Tree, rp, sorted, workspace::disk_tree as files},
    workspace::activemerge::ActiveMerge,
};

use ConflictResolution::{KeepIncoming, KeepWorkspace};

use super::harness::{TestServer, active_merge, commit_all, ignores_case, main_branch, pending_paths, working_parent, write_tree};

/// What both sides start from.
fn base_tree() -> Tree {
    Tree::new()
        .file("readme.txt", "Read me\n")
        .file("keep-incoming.txt", "base\n")
        .file("keep-workspace.txt", "base\n")
        .file("merged.txt", "base\n")
        .file("src/main.rs", "fn main() {}\n")
        .file("src/old.rs", "// old\n")
        .file("docs/guide.txt", "Guide\n")
        .dir("empty folder")
}

/// A server whose `main` has `base` and whose `main/feature`, made from it, has `feature` on top, committed by a
/// workspace of its own, and a workspace on `main`, which commits `main` on top of `base` before the merge.
struct Merging {
    server: TestServer,
    /// On `main`, where the merges are made
    ws: PathBuf,
    feature_commit: CommitId,
    main_commit: CommitId,
}

impl Merging {
    async fn new(base: &Tree, main: impl FnOnce(&Path) -> Result<(), anyhow::Error>, feature: impl FnOnce(&Path) -> Result<(), anyhow::Error>) -> Result<Self, anyhow::Error> {
        let server = TestServer::start().await?;
        let ws = server.workspace("ws").await?;
        write_tree(&ws, base)?;
        let base_commit = commit_all(&ws, "Base").await?;
        branch(&Parent::Commit(base_commit), "feature", &ws).await?;

        let other = server.workspace("other").await?;
        switch_to_branch_name("main/feature", &other).await?;
        feature(&other)?;
        let feature_commit = commit_all(&other, "On feature").await?;

        main(&ws)?;
        let main_commit = commit_all(&ws, "On main").await?;
        Ok(Self { server, ws, feature_commit, main_commit })
    }

    /// Each conflict of the merge under way, as `path: kind`, sorted.
    async fn conflicts(&self) -> Result<Vec<String>, anyhow::Error> {
        let Some(ActiveMerge::ResolvingMerge { conflicts, .. }) = active_merge(&self.ws).await? else {
            anyhow::bail!("No merge is being resolved");
        };
        Ok(sorted(conflicts.iter().map(|conflict| match &conflict.kind {
            ConflictKind::Contents => format!("{}: contents", conflict.path),
            ConflictKind::SameName { workspace_path } => format!("{}: same name as {workspace_path}", conflict.path),
        })))
    }

    /// Applies the merge and commits it, checking it's committed as a merge of the branch's commit on top of
    /// `main`'s, and that a workspace made afterwards has the same files.
    async fn apply_and_commit(&self, expected: &Tree) -> Result<CommitId, anyhow::Error> {
        apply_merge(&self.ws).await?;
        assert_eq!(files(&self.ws)?, *expected, "Applying wrote something else");
        self.commit_applied(expected).await
    }

    /// Commits the applied merge, checking as `apply_and_commit` does.
    async fn commit_applied(&self, expected: &Tree) -> Result<CommitId, anyhow::Error> {
        assert_eq!(pending_paths(&self.ws).await?, Vec::<String>::new(), "The applied merge left changes to record");
        let merge_commit = commit_all(&self.ws, "Merged").await?;
        let main = main_branch(&self.ws).await?;
        assert_eq!(self.server.latest_commit(main).await?, Some(merge_commit));
        let commit = self.server.commit(merge_commit).await?;
        assert_eq!(commit.parent_commit_id, Some(self.main_commit));
        assert_eq!(commit.merge_from_commit_id, Some(self.feature_commit));
        assert_eq!(active_merge(&self.ws).await?, None, "The merge is still under way after its commit");
        assert_eq!(working_parent(&self.ws).await?, Parent::Commit(merge_commit));
        assert_eq!(files(&self.ws)?, *expected, "Committing changed the files");

        let after = self.server.workspace("after").await?;
        assert_eq!(working_parent(&after).await?, Parent::Commit(merge_commit));
        assert_eq!(files(&after)?, *expected);
        Ok(merge_commit)
    }
}

#[tokio::test]
async fn a_merge_with_no_conflicts_is_applied_and_committed() -> Result<(), anyhow::Error> {
    let m = Merging::new(
        &base_tree(),
        |ws| {
            std::fs::write(ws.join("readme.txt"), "Read me, from main\n")?;
            std::fs::write(ws.join("main.txt"), "Only on main\n")?;
            Ok(())
        },
        |other| {
            std::fs::write(other.join("src/main.rs"), "fn main() { feature() }\n")?;
            std::fs::remove_file(other.join("src/old.rs"))?;
            std::fs::remove_dir_all(other.join("docs"))?;
            std::fs::create_dir_all(other.join("assets/icons"))?;
            std::fs::write(other.join("assets/icons/app.svg"), "<svg/>")?;
            std::fs::write(other.join("assets/data.bin"), (0..=255).collect::<Vec<u8>>())?;
            std::fs::remove_dir(other.join("empty folder"))?;
            Ok(())
        },
    ).await?;

    merge_from_branch(&"main/feature".to_owned(), &m.ws).await?;
    assert_eq!(m.conflicts().await?, Vec::<String>::new());

    let expected = base_tree()
        .file("readme.txt", "Read me, from main\n")
        .file("main.txt", "Only on main\n")
        .file("src/main.rs", "fn main() { feature() }\n")
        .without("src/old.rs")
        .without("docs")
        .file("assets/icons/app.svg", "<svg/>")
        .file("assets/data.bin", (0..=255).collect::<Vec<u8>>())
        .without("empty folder");
    m.apply_and_commit(&expected).await?;
    Ok(())
}

#[tokio::test]
async fn conflicts_resolved_each_way_are_committed() -> Result<(), anyhow::Error> {
    let m = Merging::new(
        &base_tree(),
        |ws| {
            for path in ["keep-incoming.txt", "keep-workspace.txt", "merged.txt"] {
                std::fs::write(ws.join(path), "main\n")?;
            }
            Ok(())
        },
        |other| {
            for path in ["keep-incoming.txt", "keep-workspace.txt", "merged.txt"] {
                std::fs::write(other.join(path), "feature\n")?;
            }
            std::fs::write(other.join("feature.txt"), "Only on feature\n")?;
            Ok(())
        },
    ).await?;

    merge_from_branch(&"main/feature".to_owned(), &m.ws).await?;
    assert_eq!(m.conflicts().await?, ["keep-incoming.txt: contents", "keep-workspace.txt: contents", "merged.txt: contents"]);

    resolve_conflicts(&m.ws, &[rp("keep-incoming.txt")], KeepIncoming).await?;
    resolve_conflicts(&m.ws, &[rp("keep-workspace.txt")], KeepWorkspace).await?;
    // The merge tool's result holds what it was given: the workspace's side, the ancestor's, then the incoming one
    let tool = FakeTool::new().await?;
    m.server.home.write_config(&LocalConfig {
        merge_tool: Some(tool.merge_tool("join \"$WORKSPACE\" \"$ANCESTOR\" \"$INCOMING\" \"$MERGED\"")),
        ..m.server.home.config()?
    })?;
    let output = {
        let _running = tool.running().await;
        run_merge_tool(&m.ws, &rp("merged.txt")).await?
    };
    resolve_conflict_with_merge_tool_output(&m.ws, &output).await?;

    let expected = base_tree()
        .file("keep-incoming.txt", "feature\n")
        .file("keep-workspace.txt", "main\n")
        .file("merged.txt", "main\nbase\nfeature\n")
        .file("feature.txt", "Only on feature\n");
    m.apply_and_commit(&expected).await?;
    Ok(())
}

/// A server whose `main` adds `Notes.txt` and whose `main/feature` adds `notes.txt`, which macOS and Windows read
/// as one name, merged on `main`.
async fn same_name() -> Result<Merging, anyhow::Error> {
    let m = Merging::new(
        &Tree::new().file("readme.txt", "Read me\n"),
        |ws| Ok(std::fs::write(ws.join("Notes.txt"), "main's notes\n")?),
        |other| {
            std::fs::write(other.join("notes.txt"), "feature's notes\n")?;
            std::fs::write(other.join("feature.txt"), "Only on feature\n")?;
            Ok(())
        },
    ).await?;
    merge_from_branch(&"main/feature".to_owned(), &m.ws).await?;
    assert_eq!(m.conflicts().await?, ["notes.txt: same name as Notes.txt"]);
    Ok(m)
}

#[tokio::test]
async fn a_name_clash_resolved_keeping_the_incoming_name_is_committed() -> Result<(), anyhow::Error> {
    let m = same_name().await?;
    resolve_conflicts(&m.ws, &[rp("notes.txt")], KeepIncoming).await?;
    m.apply_and_commit(&Tree::new()
        .file("readme.txt", "Read me\n")
        .file("notes.txt", "feature's notes\n")
        .file("feature.txt", "Only on feature\n")).await?;
    Ok(())
}

#[tokio::test]
async fn a_name_clash_resolved_keeping_the_workspaces_name_is_committed() -> Result<(), anyhow::Error> {
    let m = same_name().await?;
    resolve_conflicts(&m.ws, &[rp("notes.txt")], KeepWorkspace).await?;
    m.apply_and_commit(&Tree::new()
        .file("readme.txt", "Read me\n")
        .file("Notes.txt", "main's notes\n")
        .file("feature.txt", "Only on feature\n")).await?;
    Ok(())
}

/// Where case is kept, the other name can still be written beside the one kept, but the server refuses a merge commit
/// holding both, as it would any commit.
#[tokio::test]
async fn the_server_refuses_a_merge_commit_holding_both_names() -> Result<(), anyhow::Error> {
    let m = same_name().await?;
    if ignores_case(&m.ws) {
        return Ok(());
    }
    resolve_conflicts(&m.ws, &[rp("notes.txt")], KeepWorkspace).await?;
    apply_merge(&m.ws).await?;
    std::fs::write(m.ws.join("notes.txt"), "feature's notes, written again\n")?;

    let err = commit_all(&m.ws, "Both").await.expect_err("Committed both names").to_string();
    assert!(err.contains("can't both be in a commit: some systems read them as one name"), "{err}");
    assert!(err.contains("Notes.txt") && err.contains("notes.txt"), "{err}");
    let main = main_branch(&m.ws).await?;
    assert_eq!(m.server.latest_commit(main).await?, Some(m.main_commit));
    assert!(matches!(active_merge(&m.ws).await?, Some(ActiveMerge::MergeReady { .. })), "The refused commit ended the merge");

    // Without it, the merge goes through
    std::fs::remove_file(m.ws.join("notes.txt"))?;
    m.commit_applied(&Tree::new()
        .file("readme.txt", "Read me\n")
        .file("Notes.txt", "main's notes\n")
        .file("feature.txt", "Only on feature\n")).await?;
    Ok(())
}
