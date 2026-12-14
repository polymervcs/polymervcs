//! `refresh_ignored_folders`, which refreshes what's ignored in each folder whose rules may have changed, skipping a
//! folder inside another one it refreshes; and `remove_ignored_pending`, which drops the pending adds of what's ignored
//! but keeps a folder holding something tracked. `refresh_ignored` itself is tested in the integration tests
//! (`refreshignored.rs`).

use std::collections::BTreeSet;

use rstest::rstest;

use super::*;
use crate::{
    db::file::FileId,
    testing::{TestWorkspace, Tree, rp},
    workspace::{op::pending::refresh_pending, workspace::WorkspaceId},
};

mod refresh_ignored_folders {
    use super::*;

    // Every .tmp is ignored when the pending changes are refreshed, then the rule goes, so each folder refreshed adds the
    // ones under it
    #[rustfmt::skip]
    #[rstest]
    #[case::none(&[], &[])]
    #[case::one(&["a"], &["a/sub/x.tmp: Add", "a/x.tmp: Add"])]
    #[case::one_deeper(&["a/sub"], &["a/sub/x.tmp: Add"])]
    #[case::one_inside_another(&["a/sub", "a"], &["a/sub/x.tmp: Add", "a/x.tmp: Add"])]
    #[case::one_whose_name_starts_like_another(&["ab", "a"], &["a/sub/x.tmp: Add", "a/x.tmp: Add", "ab/x.tmp: Add"])]
    #[case::the_same_one_twice(&["c", "a", "c"], &["a/sub/x.tmp: Add", "a/x.tmp: Add", "c/x.tmp: Add"])]
    #[case::the_root(&["a/sub", "", "c"], &["a/sub/x.tmp: Add", "a/x.tmp: Add", "ab/x.tmp: Add", "c/x.tmp: Add", "x.tmp: Add"])]
    #[case::one_that_is_gone(&["gone", "c"], &["c/x.tmp: Add"])]
    #[tokio::test]
    async fn refreshes_each_folder_given(#[case] folders: &[&str], #[case] expected: &[&str]) -> Result<(), anyhow::Error> {
        let ws = TestWorkspace::with_tree(&Tree::new()
            .file(".pvcsignore", "*.tmp\n")
            .file("a/sub/s.txt", "s")
            .file("ab/f.txt", "f")
            .file("c/g.txt", "g")
        ).await?;
        for path in ["x.tmp", "a/x.tmp", "a/sub/x.tmp", "ab/x.tmp", "c/x.tmp"] {
            ws.write(path, "x")?;
        }
        refresh_pending(&ws.dir).await?;
        assert!(ws.pending().await?.is_empty());

        ws.write(".pvcsignore", "")?;
        refresh_ignored_folders(&ws.dir, folders.iter().map(|folder| rp(folder)).collect()).await?;
        assert_eq!(ws.pending().await?, expected);
        Ok(())
    }
}

mod remove_ignored_pending {
    use super::*;

    async fn pending(ws: &TestWorkspace, path: &str, pending_file_type: PendingFileType, is_dir: bool) -> Result<(), anyhow::Error> {
        PendingFile::upsert_by_path(rp(path))
            .pending_file_type(pending_file_type)
            .is_dir(is_dir)
            .to_be_committed(true)
            .workspace_id(WorkspaceId::default())
            .exec(&mut open_workspace_db(&ws.dir).await?)
            .await?;
        Ok(())
    }

    /// A workspace ignoring `logs/` and `*.tmp`, with pending changes in and out of what's ignored. `logs/` and
    /// `logs/inner/` are added folders holding a delete, which can't be committed without them.
    async fn workspace() -> Result<TestWorkspace, anyhow::Error> {
        let mut ws = TestWorkspace::with_tree(&Tree::new().file(".pvcsignore", "logs/\n*.tmp\n").file("a/e.txt", "e").file("top.txt", "t")).await?;
        let commit_id = ws.working_commit().await?.unwrap();
        let file_ids = ws.repo.file_ids(commit_id).await?;
        let file_id = |path: &str| -> FileId { file_ids[path] };

        pending(&ws, "logs", PendingFileType::Add, true).await?;
        pending(&ws, "logs/inner", PendingFileType::Add, true).await?;
        pending(&ws, "logs/inner/kept.txt", PendingFileType::Delete { delete_file_id: file_id("top.txt") }, false).await?;
        pending(&ws, "logs/new.txt", PendingFileType::Add, false).await?;
        pending(&ws, "logs/empty", PendingFileType::Add, true).await?;
        pending(&ws, "x.tmp", PendingFileType::Add, false).await?;
        pending(&ws, "tmp.d", PendingFileType::Add, true).await?;
        pending(&ws, "a/e.tmp", PendingFileType::Renamed { renamed_file_id: file_id("a/e.txt") }, false).await?;
        pending(&ws, "y.txt", PendingFileType::Add, false).await?;
        Ok(ws)
    }

    async fn removed(ws: &TestWorkspace, filter: impl Fn(&str) -> bool) -> Result<BTreeSet<String>, anyhow::Error> {
        let mut workspace_db = open_workspace_db(&ws.dir).await?;
        let pending_files = PendingFile::all().exec(&mut workspace_db).await?.into_iter().filter(|pending_file| filter(&pending_file.path.to_slash())).collect();
        let still_pending = remove_ignored_pending(&mut workspace_db, &mut Ignore::new(&ws.dir), pending_files).await?;
        Ok(still_pending.into_iter().map(|path| path.to_slash()).collect())
    }

    #[tokio::test]
    async fn drops_ignored_adds_but_keeps_folders_holding_something_tracked() -> Result<(), anyhow::Error> {
        let ws = workspace().await?;
        let still_pending = removed(&ws, |_| true).await?;

        let expected = ["a/e.tmp", "logs", "logs/inner", "logs/inner/kept.txt", "tmp.d", "y.txt"];
        assert_eq!(still_pending, BTreeSet::from(expected.map(str::to_string)));
        assert_eq!(ws.pending().await?, [
            "a/e.tmp: Renamed from a/e.txt",
            "logs/: Add",
            "logs/inner/: Add",
            "logs/inner/kept.txt: Delete",
            "tmp.d/: Add",
            "y.txt: Add",
        ]);
        Ok(())
    }

    // `refresh_ignored` passes only what's under the folder it refreshes
    #[tokio::test]
    async fn only_looks_at_what_it_is_given() -> Result<(), anyhow::Error> {
        let ws = workspace().await?;
        let still_pending = removed(&ws, |path| !path.starts_with("logs")).await?;

        assert_eq!(still_pending, BTreeSet::from(["a/e.tmp", "tmp.d", "y.txt"].map(str::to_string)));
        assert_eq!(ws.pending().await?, [
            "a/e.tmp: Renamed from a/e.txt",
            "logs/: Add",
            "logs/empty/: Add",
            "logs/inner/: Add",
            "logs/inner/kept.txt: Delete",
            "logs/new.txt: Add",
            "tmp.d/: Add",
            "y.txt: Add",
        ]);
        Ok(())
    }
}
