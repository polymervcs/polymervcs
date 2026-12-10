//! `rebuild_pending`, which a sync runs after moving the workspace off a commit or branch deleted on the server, to
//! the commit it falls back to. The files on disk don't change, so they're now pending changes against the new working
//! parent: what was pending, and what differs between the two commits. Each path is compared by content, so it ends up
//! as `refresh_pending` would give it from nothing pending (`as_refreshed`), with renames coming back as a delete and an
//! add, and each path that was already pending keeps whether it's to be committed.

use common::{
    db::{manytomany::ancestry::Ancestry, onetomany::branchparents::Parent},
    get_workspace,
    open_workspace_db,
    testing::{TestWorkspace, Tree},
    workspace::{
        manytomany::pendingfile::PendingFile,
        op::{
            addfile::add_file,
            changefile::change_file,
            pending::{rebuild_pending, refresh_pending, update_pending_file_to_be_committed},
            renamefile::rename_file,
        },
        workspace::{Workspace, WorkspaceId},
    },
};
use rstest::rstest;

use crate::addchangedelete::as_refreshed;

/// The commit the workspace falls back to.
fn first() -> Tree {
    Tree::new()
        .file(".pvcsignore", "*.log\n")
        .file("a/e.txt", "e")
        .file("a/sub/s.txt", "s")
        .file("dir/x.txt", "x")
        .file("g.txt", "g1")
        .file("old.txt", "old")
        .file("same.txt", "same")
        .file("tracked.log", "tracked")
}

/// The commit the workspace is on, which is deleted: `g.txt` changed, `old.txt` and `dir` deleted, `new.txt` and
/// `newdir` added, and `tracked.log` deleted (so it's ignored on disk).
fn second() -> Tree {
    first()
        .file("g.txt", "g2")
        .without("old.txt")
        .without("dir")
        .file("new.txt", "new")
        .file("newdir/n.txt", "n")
        .without("tracked.log")
}

/// A workspace on the second commit, after the first, with nothing pending. Returns the first commit, as a working
/// parent.
async fn on_second() -> Result<(TestWorkspace, Parent), anyhow::Error> {
    let mut ws = TestWorkspace::with_tree(&first()).await?;
    let first_commit = ws.repo.latest_commit(ws.repo.main).await?.unwrap();
    let second_commit = ws.repo.commit(ws.repo.main, &second()).await?;
    ws.reset_to(Parent::Commit(second_commit)).await?;
    Ok((ws, Parent::Commit(first_commit)))
}

/// Moves the workspace to `to` and rebuilds its pending changes from the commit it was on, as a sync does. Checks that
/// nothing on disk changed. Returns the pending changes.
async fn move_to(ws: &TestWorkspace, to: Parent) -> Result<Vec<String>, anyhow::Error> {
    let disk_before = ws.disk_tree()?;
    let old_root = {
        let mut workspace_db = open_workspace_db(&ws.dir).await?;
        let from = get_workspace(&mut workspace_db).await?.working_parent;
        let old_root = Ancestry::get_working_root(&mut ws.repo.db.clone(), &from).await?.map(|root| root.child_file_id);
        Workspace::update_by_workspace_id(WorkspaceId::default()).working_parent(to).exec(&mut workspace_db).await?;
        old_root
    };
    rebuild_pending(&ws.dir, old_root).await?;
    assert_eq!(ws.disk_tree()?, disk_before, "rebuild_pending changed the files on disk");
    ws.pending().await
}

async fn rename(ws: &TestWorkspace, from: &str, to: &str) -> Result<(), anyhow::Error> {
    ws.rename(from, to)?;
    rename_file(&ws.dir, &from.to_string(), to.to_string()).await
}

/// The paths a commit would take now, a folder's ending in `/`.
async fn for_commit(ws: &TestWorkspace) -> Result<Vec<String>, anyhow::Error> {
    let mut paths = PendingFile::select_for_commit(&ws.pending_files().await?).into_iter()
        .map(|pending_file| format!("{}{}", pending_file.path, if pending_file.is_dir { "/" } else { "" }))
        .collect::<Vec<_>>();
    paths.sort();
    Ok(paths)
}

async fn not_to_be_committed(ws: &TestWorkspace, path: &str) -> Result<(), anyhow::Error> {
    update_pending_file_to_be_committed(&ws.dir, false, path.to_string()).await
}

#[tokio::test]
async fn what_the_deleted_commit_changed_becomes_pending() -> Result<(), anyhow::Error> {
    let (mut ws, first_commit) = on_second().await?;
    let expected = [
        "dir/: Delete",
        "dir/x.txt: Delete",
        "g.txt: Changed",
        "new.txt: Add",
        "newdir/: Add",
        "newdir/n.txt: Add",
        "old.txt: Delete",
        "tracked.log: Delete",
    ];
    assert_eq!(move_to(&ws, first_commit).await?, expected);
    assert_eq!(as_refreshed(&mut ws).await?, expected);
    Ok(())
}

#[tokio::test]
async fn moving_forward_to_a_later_commit_works_the_same_way() -> Result<(), anyhow::Error> {
    let mut ws = TestWorkspace::with_tree(&first()).await?;
    let second_commit = ws.repo.commit(ws.repo.main, &second()).await?;
    // tracked.log is ignored, and the second commit doesn't track it, so it isn't added
    let expected = [
        "dir/: Add",
        "dir/x.txt: Add",
        "g.txt: Changed",
        "new.txt: Delete",
        "newdir/: Delete",
        "newdir/n.txt: Delete",
        "old.txt: Add",
    ];
    assert_eq!(move_to(&ws, Parent::Commit(second_commit)).await?, expected);
    assert_eq!(as_refreshed(&mut ws).await?, expected);
    Ok(())
}

#[tokio::test]
async fn moving_to_a_commit_with_the_same_tree_keeps_what_was_pending() -> Result<(), anyhow::Error> {
    let (mut ws, _) = on_second().await?;
    let same_tree = ws.repo.commit(ws.repo.main, &second()).await?;
    ws.write("g.txt", "edited")?;
    ws.write("added.txt", "added")?;
    ws.remove("same.txt")?;
    refresh_pending(&ws.dir).await?;
    not_to_be_committed(&ws, "added.txt").await?;
    let expected = ["added.txt: Add (not to be committed)", "g.txt: Changed", "same.txt: Delete"];
    assert_eq!(ws.pending().await?, expected);

    assert_eq!(move_to(&ws, Parent::Commit(same_tree)).await?, expected);
    assert_eq!(as_refreshed(&mut ws).await?, ["added.txt: Add", "g.txt: Changed", "same.txt: Delete"]);
    Ok(())
}

// Each path that was pending on the deleted commit is compared with the commit the workspace moves to, so a change
// that matches it is no longer pending
#[rustfmt::skip]
#[rstest]
#[case::a_change_back_to_what_it_is_there(&[("g.txt", "g1")], &[], &[], &[
    "dir/: Delete", "dir/x.txt: Delete", "new.txt: Add", "newdir/: Add", "newdir/n.txt: Add", "old.txt: Delete", "tracked.log: Delete",
])]
#[case::a_change_to_what_s_the_same_in_both(&[("same.txt", "edited")], &[], &[], &[
    "dir/: Delete", "dir/x.txt: Delete", "g.txt: Changed", "new.txt: Add", "newdir/: Add", "newdir/n.txt: Add", "old.txt: Delete",
    "same.txt: Changed", "tracked.log: Delete",
])]
#[case::a_delete_of_what_it_doesn_t_have(&[], &[], &["new.txt", "newdir"], &[
    "dir/: Delete", "dir/x.txt: Delete", "g.txt: Changed", "old.txt: Delete", "tracked.log: Delete",
])]
#[case::an_add_of_what_it_has(&[("old.txt", "old"), ("dir/x.txt", "x")], &[], &[], &[
    "g.txt: Changed", "new.txt: Add", "newdir/: Add", "newdir/n.txt: Add", "tracked.log: Delete",
])]
#[case::an_add_of_what_it_has_with_other_contents(&[("old.txt", "other")], &[], &[], &[
    "dir/: Delete", "dir/x.txt: Delete", "g.txt: Changed", "new.txt: Add", "newdir/: Add", "newdir/n.txt: Add", "old.txt: Changed",
    "tracked.log: Delete",
])]
#[case::a_folder_it_has_deleted(&[], &[], &["a"], &[
    "a/: Delete", "a/e.txt: Delete", "a/sub/: Delete", "a/sub/s.txt: Delete",
    "dir/: Delete", "dir/x.txt: Delete", "g.txt: Changed", "new.txt: Add", "newdir/: Add", "newdir/n.txt: Add", "old.txt: Delete", "tracked.log: Delete",
])]
#[case::a_folder_added_with_contents(&[("brand/new/y.txt", "y")], &["brand/empty"], &[], &[
    "brand/: Add", "brand/empty/: Add", "brand/new/: Add", "brand/new/y.txt: Add",
    "dir/: Delete", "dir/x.txt: Delete", "g.txt: Changed", "new.txt: Add", "newdir/: Add", "newdir/n.txt: Add", "old.txt: Delete", "tracked.log: Delete",
])]
#[case::a_file_made_a_folder(&[("g.txt/y.txt", "y")], &[], &["g.txt"], &[
    "dir/: Delete", "dir/x.txt: Delete", "g.txt/: Changed", "g.txt/y.txt: Add", "new.txt: Add", "newdir/: Add", "newdir/n.txt: Add",
    "old.txt: Delete", "tracked.log: Delete",
])]
#[case::a_folder_made_a_file(&[("a", "a file")], &[], &["a"], &[
    "a: Changed", "a/e.txt: Delete", "a/sub/: Delete", "a/sub/s.txt: Delete",
    "dir/: Delete", "dir/x.txt: Delete", "g.txt: Changed", "new.txt: Add", "newdir/: Add", "newdir/n.txt: Add", "old.txt: Delete", "tracked.log: Delete",
])]
#[case::a_folder_it_doesn_t_have_made_a_file(&[("newdir", "a file")], &[], &["newdir"], &[
    "dir/: Delete", "dir/x.txt: Delete", "g.txt: Changed", "new.txt: Add", "newdir: Add", "old.txt: Delete", "tracked.log: Delete",
])]
#[case::a_folder_it_deleted_made_again_with_other_contents(&[("dir/other.txt", "other")], &[], &[], &[
    "dir/other.txt: Add", "dir/x.txt: Delete", "g.txt: Changed", "new.txt: Add", "newdir/: Add", "newdir/n.txt: Add", "old.txt: Delete", "tracked.log: Delete",
])]
#[tokio::test]
async fn pending_changes_are_compared_with_the_new_working_parent(
    #[case] writes: &[(&str, &str)],
    #[case] folders: &[&str],
    #[case] removes: &[&str],
    #[case] expected: &[&str],
) -> Result<(), anyhow::Error> {
    let (mut ws, first_commit) = on_second().await?;
    for path in removes { ws.remove(path)?; }
    for (path, contents) in writes { ws.write(path, contents)?; }
    for path in folders { ws.mkdir(path)?; }
    refresh_pending(&ws.dir).await?;

    assert_eq!(move_to(&ws, first_commit).await?, expected);
    assert_eq!(as_refreshed(&mut ws).await?, expected);
    Ok(())
}

mod renames {
    use super::*;

    #[rustfmt::skip]
    #[rstest]
    #[case::a_file("a/e.txt", "a/e2.txt", None, &["a/e.txt: Delete", "a/e2.txt: Add"])]
    #[case::a_changed_file("a/e.txt", "a/e2.txt", Some("edited"), &["a/e.txt: Delete", "a/e2.txt: Add"])]
    #[case::a_folder("a", "b", None, &[
        "a/: Delete", "a/e.txt: Delete", "a/sub/: Delete", "a/sub/s.txt: Delete",
        "b/: Add", "b/e.txt: Add", "b/sub/: Add", "b/sub/s.txt: Add",
    ])]
    #[case::a_file_the_deleted_commit_changed("g.txt", "g2.txt", None, &["g.txt: Delete", "g2.txt: Add"])]
    #[tokio::test]
    async fn come_back_as_a_delete_and_an_add(#[case] from: &str, #[case] to: &str, #[case] edit: Option<&str>, #[case] expected: &[&str]) -> Result<(), anyhow::Error> {
        // Moved to a commit with the same tree, so only the rename is pending
        let (mut ws, _) = on_second().await?;
        let same_tree = ws.repo.commit(ws.repo.main, &second()).await?;
        rename(&ws, from, to).await?;
        if let Some(contents) = edit {
            ws.write(to, contents)?;
            change_file(&ws.dir, &ws.path(to)).await?;
        }
        assert!(ws.pending().await?.iter().all(|line| line.contains("Renamed")), "{:?}", ws.pending().await?);

        assert_eq!(move_to(&ws, Parent::Commit(same_tree)).await?, expected);
        assert_eq!(as_refreshed(&mut ws).await?, expected);
        Ok(())
    }

    #[tokio::test]
    async fn of_what_the_new_working_parent_doesn_t_have() -> Result<(), anyhow::Error> {
        let (mut ws, first_commit) = on_second().await?;
        rename(&ws, "new.txt", "new2.txt").await?;
        rename(&ws, "newdir", "newdir2").await?;
        let expected = [
            "dir/: Delete", "dir/x.txt: Delete", "g.txt: Changed", "new2.txt: Add", "newdir2/: Add", "newdir2/n.txt: Add",
            "old.txt: Delete", "tracked.log: Delete",
        ];
        assert_eq!(move_to(&ws, first_commit).await?, expected);
        assert_eq!(as_refreshed(&mut ws).await?, expected);
        Ok(())
    }

    #[tokio::test]
    async fn to_a_path_the_new_working_parent_has() -> Result<(), anyhow::Error> {
        let (mut ws, first_commit) = on_second().await?;
        rename(&ws, "new.txt", "old.txt").await?;
        let expected = ["dir/: Delete", "dir/x.txt: Delete", "g.txt: Changed", "newdir/: Add", "newdir/n.txt: Add", "old.txt: Changed", "tracked.log: Delete"];
        assert_eq!(move_to(&ws, first_commit).await?, expected);
        assert_eq!(as_refreshed(&mut ws).await?, expected);
        Ok(())
    }
}

mod to_be_committed {
    use super::*;

    #[tokio::test]
    async fn each_path_that_was_pending_keeps_it() -> Result<(), anyhow::Error> {
        let (ws, first_commit) = on_second().await?;
        ws.write("same.txt", "edited")?;
        ws.write("added.txt", "added")?;
        ws.write("g.txt", "g1")?;
        ws.remove("a")?;
        refresh_pending(&ws.dir).await?;
        for path in ["same.txt", "added.txt", "g.txt", "a/sub", "a/sub/s.txt"] {
            not_to_be_committed(&ws, path).await?;
        }

        assert_eq!(move_to(&ws, first_commit).await?, [
            "a/: Delete",
            "a/e.txt: Delete",
            "a/sub/: Delete (not to be committed)",
            "a/sub/s.txt: Delete (not to be committed)",
            "added.txt: Add (not to be committed)",
            "dir/: Delete",
            "dir/x.txt: Delete",
            "new.txt: Add",
            "newdir/: Add",
            "newdir/n.txt: Add",
            "old.txt: Delete",
            "same.txt: Changed (not to be committed)",
            "tracked.log: Delete",
        ]);
        Ok(())
    }

    #[tokio::test]
    async fn a_path_whose_change_turns_into_another_keeps_it() -> Result<(), anyhow::Error> {
        let (ws, first_commit) = on_second().await?;
        // Changed, then added on the first commit, which doesn't have it
        ws.write("new.txt", "edited")?;
        // Added, then changed
        ws.write("old.txt", "other")?;
        // Deleted, then nothing to delete
        ws.remove("newdir")?;
        refresh_pending(&ws.dir).await?;
        for path in ["new.txt", "old.txt", "newdir", "newdir/n.txt"] {
            not_to_be_committed(&ws, path).await?;
        }

        assert_eq!(move_to(&ws, first_commit).await?, [
            "dir/: Delete",
            "dir/x.txt: Delete",
            "g.txt: Changed",
            "new.txt: Add (not to be committed)",
            "old.txt: Changed (not to be committed)",
            "tracked.log: Delete",
        ]);
        Ok(())
    }

    // A rename not to be committed comes back as a delete and an add: neither may be committed on its own, or a commit
    // would take half of a change that was left out
    #[rustfmt::skip]
    #[rstest]
    #[case::a_file("a/e.txt", "a/e2.txt", &["a/e.txt: Delete (not to be committed)", "a/e2.txt: Add (not to be committed)"])]
    #[case::a_folder("a", "b", &[
        "a/: Delete (not to be committed)",
        "a/e.txt: Delete (not to be committed)",
        "a/sub/: Delete (not to be committed)",
        "a/sub/s.txt: Delete (not to be committed)",
        "b/: Add (not to be committed)",
        "b/e.txt: Add (not to be committed)",
        "b/sub/: Add (not to be committed)",
        "b/sub/s.txt: Add (not to be committed)",
    ])]
    #[tokio::test]
    async fn a_rename_keeps_it_in_both_halves(#[case] from: &str, #[case] to: &str, #[case] expected: &[&str]) -> Result<(), anyhow::Error> {
        let (mut ws, _) = on_second().await?;
        let same_tree = ws.repo.commit(ws.repo.main, &second()).await?;
        rename(&ws, from, to).await?;
        not_to_be_committed(&ws, to).await?;
        assert_eq!(move_to(&ws, Parent::Commit(same_tree)).await?, expected);
        assert!(for_commit(&ws).await?.is_empty(), "{:?}", for_commit(&ws).await?);
        Ok(())
    }

    // What's under a renamed folder keeps what it had itself, if it was pending, and the delete at its committed path
    // goes with it
    #[tokio::test]
    async fn a_change_in_a_renamed_folder_keeps_its_own() -> Result<(), anyhow::Error> {
        let (mut ws, _) = on_second().await?;
        rename(&ws, "a", "b").await?;
        ws.write("b/e.txt", "edited")?;
        change_file(&ws.dir, &ws.path("b/e.txt")).await?;
        ws.write("b/added.txt", "added")?;
        add_file(&ws.dir, &ws.path("b/added.txt"), "b/added.txt".to_string()).await?;
        not_to_be_committed(&ws, "b").await?;
        not_to_be_committed(&ws, "b/added.txt").await?;
        assert_eq!(ws.pending().await?, [
            "b/: Renamed from a/ (not to be committed)",
            "b/added.txt: Add (not to be committed)",
            "b/e.txt: Changed",
        ]);
        let same_tree = ws.repo.commit(ws.repo.main, &second()).await?;

        assert_eq!(move_to(&ws, Parent::Commit(same_tree)).await?, [
            "a/: Delete (not to be committed)",
            "a/e.txt: Delete",
            "a/sub/: Delete (not to be committed)",
            "a/sub/s.txt: Delete (not to be committed)",
            "b/: Add (not to be committed)",
            "b/added.txt: Add (not to be committed)",
            "b/e.txt: Add",
            "b/sub/: Add (not to be committed)",
            "b/sub/s.txt: Add (not to be committed)",
        ]);
        // Moves e.txt, and nothing else
        assert_eq!(for_commit(&ws).await?, ["a/e.txt", "b/", "b/e.txt"]);
        Ok(())
    }

    // The innermost rename decides: a folder renamed inside a renamed folder
    #[tokio::test]
    async fn a_rename_inside_a_renamed_folder_keeps_its_own() -> Result<(), anyhow::Error> {
        let (mut ws, _) = on_second().await?;
        rename(&ws, "a", "b").await?;
        rename(&ws, "b/sub", "b/sub2").await?;
        not_to_be_committed(&ws, "b/sub2").await?;
        assert_eq!(ws.pending().await?, ["b/: Renamed from a/", "b/sub2/: Renamed from a/sub/ (not to be committed)"]);
        let same_tree = ws.repo.commit(ws.repo.main, &second()).await?;

        assert_eq!(move_to(&ws, Parent::Commit(same_tree)).await?, [
            "a/: Delete",
            "a/e.txt: Delete",
            "a/sub/: Delete (not to be committed)",
            "a/sub/s.txt: Delete (not to be committed)",
            "b/: Add",
            "b/e.txt: Add",
            "b/sub2/: Add (not to be committed)",
            "b/sub2/s.txt: Add (not to be committed)",
        ]);
        // Moves e.txt; the folder's delete stays out while sub does
        assert_eq!(for_commit(&ws).await?, ["a/e.txt", "b/", "b/e.txt"]);
        Ok(())
    }

    // Only what's in a renamed folder goes with it, not what's beside it with a name that starts with its own
    #[tokio::test]
    async fn a_rename_takes_nothing_beside_it() -> Result<(), anyhow::Error> {
        let (mut ws, _) = on_second().await?;
        rename(&ws, "a", "b").await?;
        ws.write("b2.txt", "b2")?;
        add_file(&ws.dir, &ws.path("b2.txt"), "b2.txt".to_string()).await?;
        not_to_be_committed(&ws, "b").await?;
        not_to_be_committed(&ws, "b2.txt").await?;
        // Moves to a commit with a2.txt, which isn't on disk
        let with_a2 = ws.repo.commit(ws.repo.main, &second().file("a2.txt", "a2")).await?;

        assert_eq!(move_to(&ws, Parent::Commit(with_a2)).await?, [
            "a/: Delete (not to be committed)",
            "a/e.txt: Delete (not to be committed)",
            "a/sub/: Delete (not to be committed)",
            "a/sub/s.txt: Delete (not to be committed)",
            "a2.txt: Delete",
            "b/: Add (not to be committed)",
            "b/e.txt: Add (not to be committed)",
            "b/sub/: Add (not to be committed)",
            "b/sub/s.txt: Add (not to be committed)",
            "b2.txt: Add (not to be committed)",
        ]);
        Ok(())
    }

    // A change left out of a renamed folder that's to be committed used to come back as an add left out and a delete
    // to be committed, so the commit deleted the file from the repository
    #[tokio::test]
    async fn a_change_left_out_of_a_renamed_folder_keeps_the_file_in_a_commit() -> Result<(), anyhow::Error> {
        let (mut ws, _) = on_second().await?;
        rename(&ws, "a", "b").await?;
        ws.write("b/e.txt", "edited")?;
        change_file(&ws.dir, &ws.path("b/e.txt")).await?;
        not_to_be_committed(&ws, "b/e.txt").await?;
        let same_tree = ws.repo.commit(ws.repo.main, &second()).await?;

        assert_eq!(move_to(&ws, Parent::Commit(same_tree)).await?, [
            "a/: Delete",
            "a/e.txt: Delete (not to be committed)",
            "a/sub/: Delete",
            "a/sub/s.txt: Delete",
            "b/: Add",
            "b/e.txt: Add (not to be committed)",
            "b/sub/: Add",
            "b/sub/s.txt: Add",
        ]);
        // The folder's delete stays out while e.txt does, so e.txt stays where it's committed
        assert_eq!(for_commit(&ws).await?, ["a/sub/", "a/sub/s.txt", "b/", "b/sub/", "b/sub/s.txt"]);
        Ok(())
    }
}

mod ignored {
    use super::*;

    #[tokio::test]
    async fn an_ignored_file_the_new_working_parent_tracks_is_compared() -> Result<(), anyhow::Error> {
        // tracked.log is committed in the first commit, deleted in the second, and is back on disk, where the second
        // commit's rules ignore it
        for (contents, expected_line) in [("tracked", None), ("edited", Some("tracked.log: Changed"))] {
            let (mut ws, first_commit) = on_second().await?;
            ws.write("tracked.log", contents)?;
            ws.write("untracked.log", "untracked")?;
            refresh_pending(&ws.dir).await?;
            assert!(!ws.pending().await?.iter().any(|line| line.contains(".log")), "{:?}", ws.pending().await?);

            let mut expected = vec![
                "dir/: Delete", "dir/x.txt: Delete", "g.txt: Changed", "new.txt: Add", "newdir/: Add", "newdir/n.txt: Add",
                "old.txt: Delete",
            ];
            expected.extend(expected_line);
            expected.sort();
            assert_eq!(move_to(&ws, first_commit).await?, expected);
            assert_eq!(as_refreshed(&mut ws).await?, expected);
        }
        Ok(())
    }

    #[tokio::test]
    async fn a_file_the_new_working_parent_doesn_t_track_is_left_out() -> Result<(), anyhow::Error> {
        // On the first commit, with tracked.log on disk, moving to the second leaves tracked.log ignored and untracked
        let mut ws = TestWorkspace::with_tree(&first()).await?;
        let second_commit = ws.repo.commit(ws.repo.main, &second()).await?;
        let pending = move_to(&ws, Parent::Commit(second_commit)).await?;
        assert!(!pending.iter().any(|line| line.contains("tracked.log")), "{pending:?}");
        assert_eq!(as_refreshed(&mut ws).await?, pending);
        Ok(())
    }
}

#[tokio::test]
async fn moving_to_a_branch_with_no_commits_adds_everything() -> Result<(), anyhow::Error> {
    let mut ws = TestWorkspace::new().await?;
    let empty = ws.repo.branch("empty", Parent::Branch(ws.repo.main)).await?;
    let commit_id = ws.repo.commit(ws.repo.main, &first()).await?;
    ws.reset_to(Parent::Commit(commit_id)).await?;
    ws.write("pending.txt", "pending")?;
    refresh_pending(&ws.dir).await?;
    assert_eq!(ws.repo.parent_commit_id(&Parent::Branch(empty)).await?, None);

    let expected = [
        ".pvcsignore: Add",
        "a/: Add",
        "a/e.txt: Add",
        "a/sub/: Add",
        "a/sub/s.txt: Add",
        "dir/: Add",
        "dir/x.txt: Add",
        "g.txt: Add",
        "old.txt: Add",
        "pending.txt: Add",
        "same.txt: Add",
    ];
    assert_eq!(move_to(&ws, Parent::Branch(empty)).await?, expected);
    assert_eq!(as_refreshed(&mut ws).await?, expected);
    Ok(())
}

#[tokio::test]
async fn moving_from_a_branch_with_no_commits_compares_everything() -> Result<(), anyhow::Error> {
    let mut ws = TestWorkspace::new().await?;
    let empty = ws.repo.branch("empty", Parent::Branch(ws.repo.main)).await?;
    let commit_id = ws.repo.commit(ws.repo.main, &first()).await?;
    ws.reset_to(Parent::Branch(empty)).await?;
    for (path, contents) in [(".pvcsignore", "*.log\n"), ("a/e.txt", "e"), ("g.txt", "edited"), ("tracked.log", "tracked"), ("extra.txt", "extra")] {
        ws.write(path, contents)?;
    }
    refresh_pending(&ws.dir).await?;
    not_to_be_committed(&ws, "extra.txt").await?;
    assert_eq!(ws.pending().await?, [".pvcsignore: Add", "a/: Add", "a/e.txt: Add", "extra.txt: Add (not to be committed)", "g.txt: Add"]);

    assert_eq!(move_to(&ws, Parent::Commit(commit_id)).await?, [
        "a/sub/: Delete",
        "a/sub/s.txt: Delete",
        "dir/: Delete",
        "dir/x.txt: Delete",
        "extra.txt: Add (not to be committed)",
        "g.txt: Changed",
        "old.txt: Delete",
        "same.txt: Delete",
    ]);
    Ok(())
}
