//! `merge`, what merging one commit into another takes: `merge(db, to, from)` merges the incoming commit `from` into
//! the workspace's commit `to`, from their common ancestor.
//!
//! It gives the conflicts, files both sides changed in different ways, and the clean files, what the incoming side
//! changed where the workspace's side left things as they were in the common ancestor. Inside both, `from` is the
//! workspace's version and `to` the incoming one (the reverse of the arguments). Changes only the workspace's side
//! made aren't listed, nor are changes both made the same way. Where one side deleted something and the other changed
//! it, the workspace's side wins: nothing is listed.
//!
//! Unchanged files and folders keep their `FileId` from the parent commit; a folder gets a new one when anything in it
//! changes, but those changes are listed on their own, so a folder is only listed when it's added, deleted, or changes
//! between file and folder.
//!
//! The common ancestor is the latest commit both are built on, through the commits before them and the commits merged
//! into them.

use std::collections::BTreeMap;

use common::{
    db::{
        commit::CommitId,
        file::FileId,
        onetomany::branchparents::Parent,
        op::merge::{merge, ConflictKind, MergeConflict, MergeFile, MergeFileType},
    },
    testing::{TestRepo, Tree, rp},
};

fn add(path: &str, added_file_id: FileId, is_dir: bool) -> MergeFile {
    MergeFile { path: rp(path), merge_file_type: MergeFileType::Add { added_file_id }, is_dir }
}

fn changed(path: &str, changed_file_id: FileId, is_dir: bool) -> MergeFile {
    MergeFile { path: rp(path), merge_file_type: MergeFileType::Changed { changed_file_id }, is_dir }
}

fn delete(path: &str, delete_file_id: FileId, is_dir: bool) -> MergeFile {
    MergeFile { path: rp(path), merge_file_type: MergeFileType::Delete { delete_file_id }, is_dir }
}

fn conflict(path: &str, from: FileId, ancestor: FileId, to: FileId) -> MergeConflict {
    MergeConflict { path: rp(path), from, ancestor, to, resolution: None, kind: ConflictKind::Contents }
}

/// Files and folders at three depths.
fn base_tree() -> Tree {
    Tree::new()
        .file("a.txt", "a")
        .file("b/c.txt", "c")
        .file("b/d/e.txt", "e")
        .file("f.txt", "f")
}

/// A repository where `ancestor` is committed on `main`, a `feature` branch made from it has `incoming` as its one
/// commit, and `main` then has `workspace` committed on top of `ancestor`.
struct ThreeWay {
    repo: TestRepo,
    ancestor: CommitId,
    workspace: CommitId,
    incoming: CommitId,
}

impl ThreeWay {
    async fn new(ancestor: &Tree, workspace: &Tree, incoming: &Tree) -> Result<Self, anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let ancestor = repo.commit(repo.main, ancestor).await?;
        let feature = repo.branch("feature", Parent::Commit(ancestor)).await?;
        let incoming = repo.commit(feature, incoming).await?;
        let workspace = repo.commit(repo.main, workspace).await?;
        Ok(ThreeWay { repo, ancestor, workspace, incoming })
    }

    /// Merges the incoming commit into the workspace's.
    async fn merge(&mut self) -> Result<(Vec<MergeConflict>, Vec<MergeFile>), anyhow::Error> {
        merge(&mut self.repo.db, &self.workspace, &self.incoming).await
    }

    async fn ancestor_ids(&mut self) -> Result<BTreeMap<String, FileId>, anyhow::Error> {
        self.repo.file_ids(self.ancestor).await
    }

    async fn workspace_ids(&mut self) -> Result<BTreeMap<String, FileId>, anyhow::Error> {
        self.repo.file_ids(self.workspace).await
    }

    async fn incoming_ids(&mut self) -> Result<BTreeMap<String, FileId>, anyhow::Error> {
        self.repo.file_ids(self.incoming).await
    }
}

/// Merges `incoming` into `workspace`, both made from `ancestor`.
async fn merged(ancestor: &Tree, workspace: &Tree, incoming: &Tree) -> Result<(ThreeWay, Vec<MergeConflict>, Vec<MergeFile>), anyhow::Error> {
    let mut three_way = ThreeWay::new(ancestor, workspace, incoming).await?;
    let (conflicts, clean_files) = three_way.merge().await?;
    Ok((three_way, conflicts, clean_files))
}

async fn merge_error(repo: &mut TestRepo, to: CommitId, from: CommitId) -> String {
    match merge(&mut repo.db, &to, &from).await {
        Ok(result) => panic!("Merging {from} into {to} gave {result:?}, not an error"),
        Err(err) => err.to_string(),
    }
}

mod errors {
    use super::*;

    #[tokio::test]
    async fn a_commit_cant_be_merged_into_itself() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let commit = repo.commit(repo.main, &base_tree()).await?;
        assert_eq!(merge_error(&mut repo, commit, commit).await, "Cannot merge commit into itself");
        Ok(())
    }

    #[tokio::test]
    async fn an_earlier_commit_on_the_same_branch_is_already_in_the_history() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let first = repo.commit(repo.main, &base_tree()).await?;
        let second = repo.commit(repo.main, &base_tree().file("g.txt", "g")).await?;
        assert_eq!(merge_error(&mut repo, second, first).await, "Commit 0 is already in the history of commit 1");
        Ok(())
    }

    #[tokio::test]
    async fn the_commit_a_branch_was_made_from_is_already_in_its_history() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let first = repo.commit(repo.main, &base_tree()).await?;
        let feature = repo.branch("feature", Parent::Commit(first)).await?;
        let feature_commit = repo.commit(feature, &base_tree().file("g.txt", "g")).await?;
        let sub = repo.branch("sub", Parent::Commit(feature_commit)).await?;
        let sub_commit = repo.commit(sub, &base_tree().file("h.txt", "h")).await?;

        assert_eq!(merge_error(&mut repo, feature_commit, first).await, "Commit 0 is already in the history of commit 1");
        assert_eq!(merge_error(&mut repo, sub_commit, first).await, "Commit 0 is already in the history of commit 2");
        assert_eq!(merge_error(&mut repo, sub_commit, feature_commit).await, "Commit 1 is already in the history of commit 2");
        Ok(())
    }

    #[tokio::test]
    async fn a_commit_merged_before_is_already_in_the_history() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let first = repo.commit(repo.main, &base_tree()).await?;
        let feature = repo.branch("feature", Parent::Commit(first)).await?;
        let feature_commit = repo.commit(feature, &base_tree().file("g.txt", "g")).await?;
        let merge_commit = repo.merge_commit(repo.main, feature_commit, &base_tree().file("g.txt", "g")).await?;
        let later = repo.commit(repo.main, &base_tree().without("f.txt").file("g.txt", "g")).await?;

        assert_eq!(merge_error(&mut repo, merge_commit, feature_commit).await, "Commit 1 is already in the history of commit 2");
        assert_eq!(merge_error(&mut repo, later, feature_commit).await, "Commit 1 is already in the history of commit 3");
        Ok(())
    }

    #[tokio::test]
    async fn branches_made_before_any_commit_have_no_common_ancestor() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let feature = repo.branch("feature", Parent::Branch(repo.main)).await?;
        let feature_commit = repo.commit(feature, &base_tree()).await?;
        let main_commit = repo.commit(repo.main, &base_tree()).await?;

        assert_eq!(merge_error(&mut repo, main_commit, feature_commit).await, "Commits 1 and 0 have no common ancestor");
        assert_eq!(merge_error(&mut repo, feature_commit, main_commit).await, "Commits 0 and 1 have no common ancestor");
        Ok(())
    }

    #[tokio::test]
    async fn a_missing_commit_is_an_error() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let commit = repo.commit(repo.main, &base_tree()).await?;
        assert_eq!(merge_error(&mut repo, CommitId(99), commit).await, "Commit 99 not found");
        assert_eq!(merge_error(&mut repo, commit, CommitId(99)).await, "Commit 99 not found");
        Ok(())
    }

    #[tokio::test]
    async fn a_deleted_commit_is_an_error() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let first = repo.commit(repo.main, &base_tree()).await?;
        let feature = repo.branch("feature", Parent::Commit(first)).await?;
        let feature_commit = repo.commit(feature, &base_tree().file("g.txt", "g")).await?;
        let main_commit = repo.commit(repo.main, &base_tree().file("h.txt", "h")).await?;
        repo.delete_commit(feature_commit).await?;

        assert_eq!(merge_error(&mut repo, main_commit, feature_commit).await, "Commit 1 not found");
        assert_eq!(merge_error(&mut repo, feature_commit, main_commit).await, "Commit 1 not found");
        Ok(())
    }
}

mod common_ancestor {
    use super::*;

    #[tokio::test]
    async fn a_later_commit_on_the_same_branch_takes_everything_it_changed() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let first = repo.commit(repo.main, &base_tree()).await?;
        let second = repo.commit(repo.main, &base_tree().file("a.txt", "a2").without("f.txt").file("g.txt", "g")).await?;
        let (first_ids, second_ids) = (repo.file_ids(first).await?, repo.file_ids(second).await?);

        let (conflicts, clean_files) = merge(&mut repo.db, &first, &second).await?;
        assert_eq!(conflicts, []);
        assert_eq!(clean_files, [
            changed("a.txt", second_ids["a.txt"], false),
            delete("f.txt", first_ids["f.txt"], false),
            add("g.txt", second_ids["g.txt"], false),
        ]);
        Ok(())
    }

    #[tokio::test]
    async fn a_branch_of_a_branch_merges_from_where_they_split() -> Result<(), anyhow::Error> {
        // main: 0 -> 3; feature (from 0): 1; sub (from 1): 2. Merging 2 into 3 is from 0, so feature's change is taken
        let mut repo = TestRepo::new().await?;
        let first = repo.commit(repo.main, &base_tree()).await?;
        let feature = repo.branch("feature", Parent::Commit(first)).await?;
        let feature_commit = repo.commit(feature, &base_tree().file("a.txt", "feature")).await?;
        let sub = repo.branch("sub", Parent::Commit(feature_commit)).await?;
        let sub_commit = repo.commit(sub, &base_tree().file("a.txt", "feature").file("g.txt", "sub")).await?;
        let main_commit = repo.commit(repo.main, &base_tree().file("f.txt", "main")).await?;
        let sub_ids = repo.file_ids(sub_commit).await?;

        let (conflicts, clean_files) = merge(&mut repo.db, &main_commit, &sub_commit).await?;
        assert_eq!(conflicts, []);
        assert_eq!(clean_files, [changed("a.txt", sub_ids["a.txt"], false), add("g.txt", sub_ids["g.txt"], false)]);
        Ok(())
    }

    #[tokio::test]
    async fn a_branch_merges_from_the_commit_its_parent_branch_was_made_from() -> Result<(), anyhow::Error> {
        // sub was made from feature before feature had commits, so it builds on 0 as feature does
        let mut repo = TestRepo::new().await?;
        let first = repo.commit(repo.main, &base_tree()).await?;
        let feature = repo.branch("feature", Parent::Commit(first)).await?;
        let sub = repo.branch("sub", Parent::Branch(feature)).await?;
        let feature_commit = repo.commit(feature, &base_tree().file("a.txt", "feature")).await?;
        let sub_commit = repo.commit(sub, &base_tree().file("f.txt", "sub")).await?;
        let sub_ids = repo.file_ids(sub_commit).await?;

        let (conflicts, clean_files) = merge(&mut repo.db, &feature_commit, &sub_commit).await?;
        assert_eq!(conflicts, []);
        assert_eq!(clean_files, [changed("f.txt", sub_ids["f.txt"], false)]);
        Ok(())
    }

    #[tokio::test]
    async fn the_parent_branch_merges_into_a_branch_from_where_they_split() -> Result<(), anyhow::Error> {
        let mut three_way = ThreeWay::new(&base_tree(), &base_tree().file("a.txt", "main"), &base_tree().file("f.txt", "feature")).await?;
        let workspace_ids = three_way.workspace_ids().await?;

        // The other way: main's commit into feature's
        let (conflicts, clean_files) = merge(&mut three_way.repo.db, &three_way.incoming, &three_way.workspace).await?;
        assert_eq!(conflicts, []);
        assert_eq!(clean_files, [changed("a.txt", workspace_ids["a.txt"], false)]);
        Ok(())
    }

    /// main: 0 -> 2 (merges 1) -> 3; feature (from 0): 1 -> 4. Merging 4 into 3 is from 1, the commit merged before, so
    /// what the first merge took isn't taken again.
    #[tokio::test]
    async fn merging_a_branch_again_starts_from_the_commit_merged_before() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let first = repo.commit(repo.main, &base_tree()).await?;
        let feature = repo.branch("feature", Parent::Commit(first)).await?;
        let with_g = base_tree().file("a.txt", "feature").file("g.txt", "g");
        let feature_commit = repo.commit(feature, &with_g).await?;
        repo.merge_commit(repo.main, feature_commit, &with_g).await?;
        // After the merge, main changes a.txt again and deletes g.txt
        let main_commit = repo.commit(repo.main, &base_tree().file("a.txt", "main")).await?;
        let later_feature_commit = repo.commit(feature, &with_g.clone().file("h.txt", "h")).await?;
        let feature_ids = repo.file_ids(later_feature_commit).await?;

        let (conflicts, clean_files) = merge(&mut repo.db, &main_commit, &later_feature_commit).await?;
        assert_eq!(conflicts, []);
        assert_eq!(clean_files, [add("h.txt", feature_ids["h.txt"], false)]);
        Ok(())
    }

    /// main: 0 -> 1 -> 3 -> 4; feature (from 0): 2 (merges 1) -> 5. Merging 5 into 4 is from 1.
    #[tokio::test]
    async fn merging_back_starts_from_the_commit_merged_the_other_way() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let first = repo.commit(repo.main, &base_tree()).await?;
        let feature = repo.branch("feature", Parent::Commit(first)).await?;
        let main_change = repo.commit(repo.main, &base_tree().file("a.txt", "main")).await?;
        repo.merge_commit(feature, main_change, &base_tree().file("a.txt", "main")).await?;
        repo.commit(repo.main, &base_tree().file("a.txt", "main again")).await?;
        let main_commit = repo.commit(repo.main, &base_tree().file("a.txt", "main again").file("b/c.txt", "main")).await?;
        let feature_commit = repo.commit(feature, &base_tree().file("a.txt", "main").file("f.txt", "feature")).await?;
        let feature_ids = repo.file_ids(feature_commit).await?;

        let (conflicts, clean_files) = merge(&mut repo.db, &main_commit, &feature_commit).await?;
        assert_eq!(conflicts, []);
        assert_eq!(clean_files, [changed("f.txt", feature_ids["f.txt"], false)]);
        Ok(())
    }

    /// main: 0 -> 2 (merges 1) -> 3; feature (from 0): 1 -> 4 (merges 3). Both 1 and 3 are in both histories, and 3
    /// is the later one: merging 3 into 4 is refused, and merging 4 into 3 takes nothing.
    #[tokio::test]
    async fn the_latest_shared_commit_is_the_common_ancestor() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let first = repo.commit(repo.main, &base_tree()).await?;
        let feature = repo.branch("feature", Parent::Commit(first)).await?;
        let feature_tree = base_tree().file("g.txt", "g");
        let feature_commit = repo.commit(feature, &feature_tree).await?;
        repo.merge_commit(repo.main, feature_commit, &feature_tree).await?;
        let main_commit = repo.commit(repo.main, &feature_tree.clone().file("f.txt", "main")).await?;
        let feature_merge = repo.merge_commit(feature, main_commit, &feature_tree.clone().file("f.txt", "main")).await?;

        assert_eq!(merge_error(&mut repo, feature_merge, main_commit).await, "Commit 3 is already in the history of commit 4");
        let (conflicts, clean_files) = merge(&mut repo.db, &main_commit, &feature_merge).await?;
        assert_eq!((conflicts, clean_files), (vec![], vec![]));
        Ok(())
    }
}

mod conflicts {
    use super::*;

    #[tokio::test]
    async fn a_file_both_sides_changed_differently_conflicts() -> Result<(), anyhow::Error> {
        let (mut three_way, conflicts, clean_files) = merged(
            &base_tree(),
            &base_tree().file("b/d/e.txt", "workspace"),
            &base_tree().file("b/d/e.txt", "incoming"),
        ).await?;
        let (ancestor, workspace, incoming) = (three_way.ancestor_ids().await?, three_way.workspace_ids().await?, three_way.incoming_ids().await?);

        assert_eq!(conflicts, [conflict("b/d/e.txt", workspace["b/d/e.txt"], ancestor["b/d/e.txt"], incoming["b/d/e.txt"])]);
        assert_eq!(clean_files, []);
        Ok(())
    }

    #[tokio::test]
    async fn the_same_change_on_both_sides_isnt_a_conflict() -> Result<(), anyhow::Error> {
        let both = base_tree().file("a.txt", "both").without("f.txt").file("b/new.txt", "new");
        let (_, conflicts, clean_files) = merged(&base_tree(), &both, &both).await?;
        assert_eq!(conflicts, []);
        assert_eq!(clean_files, []);
        Ok(())
    }

    #[tokio::test]
    async fn a_file_both_sides_added_differently_conflicts_with_the_incoming_one_as_its_ancestor() -> Result<(), anyhow::Error> {
        let (mut three_way, conflicts, clean_files) = merged(
            &base_tree(),
            &base_tree().file("b/new.txt", "workspace"),
            &base_tree().file("b/new.txt", "incoming"),
        ).await?;
        let (workspace, incoming) = (three_way.workspace_ids().await?, three_way.incoming_ids().await?);

        assert_eq!(conflicts, [conflict("b/new.txt", workspace["b/new.txt"], incoming["b/new.txt"], incoming["b/new.txt"])]);
        assert_eq!(clean_files, []);
        Ok(())
    }

    #[tokio::test]
    async fn a_file_one_side_changed_doesnt_conflict() -> Result<(), anyhow::Error> {
        let (_, conflicts, _) = merged(&base_tree(), &base_tree().file("a.txt", "workspace"), &base_tree().file("f.txt", "incoming")).await?;
        assert_eq!(conflicts, []);
        Ok(())
    }

    #[tokio::test]
    async fn a_file_changed_back_to_the_other_sides_contents_doesnt_conflict() -> Result<(), anyhow::Error> {
        // The incoming side changed a.txt and back, so it's as in the common ancestor
        let mut repo = TestRepo::new().await?;
        let first = repo.commit(repo.main, &base_tree()).await?;
        let feature = repo.branch("feature", Parent::Commit(first)).await?;
        repo.commit(feature, &base_tree().file("a.txt", "changed")).await?;
        let incoming = repo.commit(feature, &base_tree()).await?;
        let workspace = repo.commit(repo.main, &base_tree().file("a.txt", "workspace")).await?;

        let (conflicts, clean_files) = merge(&mut repo.db, &workspace, &incoming).await?;
        assert_eq!((conflicts, clean_files), (vec![], vec![]));
        Ok(())
    }

    /// Neither side's file was there before, as when both added it.
    #[tokio::test]
    async fn a_folder_both_sides_changed_into_different_files_conflicts_with_the_incoming_one_as_its_ancestor() -> Result<(), anyhow::Error> {
        let (mut three_way, conflicts, clean_files) = merged(
            &base_tree(),
            &base_tree().without("b").file("b", "workspace"),
            &base_tree().without("b").file("b", "incoming"),
        ).await?;
        let (workspace, incoming) = (three_way.workspace_ids().await?, three_way.incoming_ids().await?);

        assert_eq!(conflicts, [conflict("b", workspace["b"], incoming["b"], incoming["b"])]);
        assert_eq!(clean_files, []);
        Ok(())
    }

    #[tokio::test]
    async fn a_folder_both_sides_changed_into_the_same_file_doesnt_conflict() -> Result<(), anyhow::Error> {
        let both = base_tree().without("b").file("b", "both");
        let (_, conflicts, clean_files) = merged(&base_tree(), &both, &both).await?;
        assert_eq!((conflicts, clean_files), (vec![], vec![]));
        Ok(())
    }

    /// Where one side has a folder, its files conflict on their own; the folder itself never does.
    #[tokio::test]
    async fn folders_dont_conflict() -> Result<(), anyhow::Error> {
        // Both changed a.txt into a folder, and added `new`, one as a folder and one as a file
        let (_, conflicts, _) = merged(
            &base_tree(),
            &base_tree().without("a.txt").file("a.txt/x.txt", "workspace").file("a.txt/both.txt", "workspace").dir("new"),
            &base_tree().without("a.txt").file("a.txt/y.txt", "incoming").file("a.txt/both.txt", "incoming").file("new", "incoming"),
        ).await?;
        let paths = conflicts.iter().map(|conflict| conflict.path.to_slash()).collect::<Vec<_>>();
        assert_eq!(paths, ["a.txt/both.txt"]);
        Ok(())
    }

    #[tokio::test]
    async fn conflicts_are_sorted_by_path() -> Result<(), anyhow::Error> {
        let paths = ["z.txt", "a.txt", "b/d/e.txt", "b/c.txt", "f.txt", "b/new.txt", "m/n.txt"];
        let (workspace, incoming) = paths.iter().fold((base_tree(), base_tree()), |(workspace, incoming), path| {
            (workspace.file(path, format!("{path} workspace")), incoming.file(path, format!("{path} incoming")))
        });
        let (_, conflicts, _) = merged(&base_tree(), &workspace, &incoming).await?;

        let conflict_paths = conflicts.iter().map(|conflict| conflict.path.to_slash()).collect::<Vec<_>>();
        assert_eq!(conflict_paths, ["a.txt", "b/c.txt", "b/d/e.txt", "b/new.txt", "f.txt", "m/n.txt", "z.txt"]);
        Ok(())
    }
}

mod clean_files {
    use super::*;

    #[tokio::test]
    async fn nothing_changed_on_either_side_takes_nothing() -> Result<(), anyhow::Error> {
        let (_, conflicts, clean_files) = merged(&base_tree(), &base_tree().file("g.txt", "g"), &base_tree()).await?;
        assert_eq!((conflicts, clean_files), (vec![], vec![]));
        Ok(())
    }

    #[tokio::test]
    async fn changes_only_the_workspace_made_arent_listed() -> Result<(), anyhow::Error> {
        let workspace = base_tree().file("a.txt", "workspace").without("b/d").file("g/h.txt", "h").without("f.txt").file("f.txt/x", "x");
        let (_, conflicts, clean_files) = merged(&base_tree(), &workspace, &base_tree()).await?;
        assert_eq!((conflicts, clean_files), (vec![], vec![]));
        Ok(())
    }

    #[tokio::test]
    async fn an_added_file_is_taken() -> Result<(), anyhow::Error> {
        let (mut three_way, conflicts, clean_files) = merged(&base_tree(), &base_tree(), &base_tree().file("b/d/new.txt", "new")).await?;
        let incoming = three_way.incoming_ids().await?;
        assert_eq!(conflicts, []);
        assert_eq!(clean_files, [add("b/d/new.txt", incoming["b/d/new.txt"], false)]);
        Ok(())
    }

    #[tokio::test]
    async fn an_added_folder_is_taken_with_everything_in_it() -> Result<(), anyhow::Error> {
        let (mut three_way, _, clean_files) = merged(
            &base_tree(),
            &base_tree(),
            &base_tree().file("new/x.txt", "x").file("new/sub/y.txt", "y").dir("new/empty").dir("empty"),
        ).await?;
        let incoming = three_way.incoming_ids().await?;
        assert_eq!(clean_files, [
            add("empty", incoming["empty"], true),
            add("new", incoming["new"], true),
            add("new/empty", incoming["new/empty"], true),
            add("new/sub", incoming["new/sub"], true),
            add("new/sub/y.txt", incoming["new/sub/y.txt"], false),
            add("new/x.txt", incoming["new/x.txt"], false),
        ]);
        Ok(())
    }

    #[tokio::test]
    async fn a_changed_file_is_taken_without_the_folders_its_in() -> Result<(), anyhow::Error> {
        let (mut three_way, _, clean_files) = merged(&base_tree(), &base_tree().file("b/c.txt", "workspace"), &base_tree().file("b/d/e.txt", "incoming")).await?;
        let incoming = three_way.incoming_ids().await?;
        assert_eq!(clean_files, [changed("b/d/e.txt", incoming["b/d/e.txt"], false)]);
        Ok(())
    }

    #[tokio::test]
    async fn a_deleted_file_is_taken_with_the_workspaces_file_id() -> Result<(), anyhow::Error> {
        // The workspace changed something beside it, so its folder has a new FileId; the file itself kept its own
        let (mut three_way, _, clean_files) = merged(&base_tree(), &base_tree().file("b/c.txt", "workspace"), &base_tree().without("b/d/e.txt")).await?;
        let (ancestor, workspace) = (three_way.ancestor_ids().await?, three_way.workspace_ids().await?);
        assert_eq!(workspace["b/d/e.txt"], ancestor["b/d/e.txt"]);
        assert_eq!(clean_files, [delete("b/d/e.txt", workspace["b/d/e.txt"], false)]);
        Ok(())
    }

    #[tokio::test]
    async fn a_deleted_folder_is_taken_with_everything_in_it() -> Result<(), anyhow::Error> {
        // apply_merge deletes only the topmost path, but every one is listed
        let ancestor = base_tree().dir("b/empty");
        let (mut three_way, _, clean_files) = merged(&ancestor, &ancestor.clone().file("a.txt", "workspace"), &ancestor.clone().without("b")).await?;
        let workspace = three_way.workspace_ids().await?;
        assert_eq!(clean_files, [
            delete("b", workspace["b"], true),
            delete("b/c.txt", workspace["b/c.txt"], false),
            delete("b/d", workspace["b/d"], true),
            delete("b/d/e.txt", workspace["b/d/e.txt"], false),
            delete("b/empty", workspace["b/empty"], true),
        ]);
        Ok(())
    }

    #[tokio::test]
    async fn a_file_changed_into_a_folder_is_taken_with_what_it_holds() -> Result<(), anyhow::Error> {
        let (mut three_way, _, clean_files) = merged(&base_tree(), &base_tree(), &base_tree().without("f.txt").file("f.txt/x.txt", "x")).await?;
        let incoming = three_way.incoming_ids().await?;
        assert_eq!(clean_files, [changed("f.txt", incoming["f.txt"], true), add("f.txt/x.txt", incoming["f.txt/x.txt"], false)]);
        Ok(())
    }

    /// The workspace changed `f.txt` and back, so its `f.txt` has a new FileId but is as in the common ancestor, and the
    /// incoming side changing it into a folder is still clean, with what's in the folder.
    #[tokio::test]
    async fn a_file_changed_into_a_folder_is_taken_when_the_workspace_changed_it_back() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let ancestor = repo.commit(repo.main, &base_tree()).await?;
        let feature = repo.branch("feature", Parent::Commit(ancestor)).await?;
        let incoming = repo.commit(feature, &base_tree().without("f.txt").file("f.txt/x.txt", "x")).await?;
        repo.commit(repo.main, &base_tree().file("f.txt", "changed")).await?;
        let workspace = repo.commit(repo.main, &base_tree()).await?;
        assert_ne!(repo.file_ids(workspace).await?["f.txt"], repo.file_ids(ancestor).await?["f.txt"]);

        let (conflicts, clean_files) = merge(&mut repo.db, &workspace, &incoming).await?;
        let incoming = repo.file_ids(incoming).await?;
        assert_eq!(conflicts, []);
        assert_eq!(clean_files, [changed("f.txt", incoming["f.txt"], true), add("f.txt/x.txt", incoming["f.txt/x.txt"], false)]);
        Ok(())
    }

    #[tokio::test]
    async fn a_folder_changed_into_a_file_is_taken_with_what_it_held_deleted() -> Result<(), anyhow::Error> {
        let (mut three_way, _, clean_files) = merged(&base_tree(), &base_tree(), &base_tree().without("b/d").file("b/d", "d")).await?;
        let (workspace, incoming) = (three_way.workspace_ids().await?, three_way.incoming_ids().await?);
        assert_eq!(clean_files, [changed("b/d", incoming["b/d"], false), delete("b/d/e.txt", workspace["b/d/e.txt"], false)]);
        Ok(())
    }

    #[tokio::test]
    async fn an_empty_folder_changed_into_a_file_and_back() -> Result<(), anyhow::Error> {
        let ancestor = base_tree().dir("empty").file("file", "file");
        let (mut three_way, _, clean_files) = merged(&ancestor, &ancestor, &ancestor.clone().without("empty").file("empty", "x").without("file").dir("file")).await?;
        let incoming = three_way.incoming_ids().await?;
        assert_eq!(clean_files, [changed("empty", incoming["empty"], false), changed("file", incoming["file"], true)]);
        Ok(())
    }

    #[tokio::test]
    async fn a_file_both_sides_deleted_isnt_listed() -> Result<(), anyhow::Error> {
        let both = base_tree().without("a.txt").without("b/d");
        let (_, conflicts, clean_files) = merged(&base_tree(), &both, &both).await?;
        assert_eq!((conflicts, clean_files), (vec![], vec![]));
        Ok(())
    }

    #[tokio::test]
    async fn a_file_the_workspace_deleted_and_the_incoming_side_changed_stays_deleted() -> Result<(), anyhow::Error> {
        let (_, conflicts, clean_files) = merged(
            &base_tree(),
            &base_tree().without("a.txt").without("b/d"),
            &base_tree().file("a.txt", "incoming").file("b/d/e.txt", "incoming"),
        ).await?;
        assert_eq!((conflicts, clean_files), (vec![], vec![]));
        Ok(())
    }

    #[tokio::test]
    async fn a_file_the_workspace_changed_and_the_incoming_side_deleted_stays_changed() -> Result<(), anyhow::Error> {
        let (_, conflicts, clean_files) = merged(&base_tree(), &base_tree().file("a.txt", "workspace"), &base_tree().without("a.txt")).await?;
        assert_eq!((conflicts, clean_files), (vec![], vec![]));
        Ok(())
    }

    #[tokio::test]
    async fn an_add_in_a_folder_the_workspace_deleted_is_skipped() -> Result<(), anyhow::Error> {
        let (mut three_way, _, clean_files) = merged(
            &base_tree(),
            &base_tree().without("b"),
            &base_tree().file("b/new.txt", "new").file("b/d/sub/deep.txt", "deep").file("top.txt", "top"),
        ).await?;
        let incoming = three_way.incoming_ids().await?;
        assert_eq!(clean_files, [add("top.txt", incoming["top.txt"], false)]);
        Ok(())
    }

    #[tokio::test]
    async fn a_folder_delete_is_skipped_while_the_workspace_changed_something_in_it() -> Result<(), anyhow::Error> {
        // What the workspace left as it was is still deleted
        let (mut three_way, _, clean_files) = merged(&base_tree(), &base_tree().file("b/d/e.txt", "workspace"), &base_tree().without("b")).await?;
        let workspace = three_way.workspace_ids().await?;
        assert_eq!(clean_files, [delete("b/c.txt", workspace["b/c.txt"], false)]);
        Ok(())
    }

    #[tokio::test]
    async fn a_folder_delete_is_skipped_while_the_workspace_added_something_in_it() -> Result<(), anyhow::Error> {
        let (mut three_way, _, clean_files) = merged(&base_tree(), &base_tree().dir("b/d/new"), &base_tree().without("b")).await?;
        let workspace = three_way.workspace_ids().await?;
        assert_eq!(clean_files, [delete("b/c.txt", workspace["b/c.txt"], false), delete("b/d/e.txt", workspace["b/d/e.txt"], false)]);
        Ok(())
    }

    #[tokio::test]
    async fn a_folder_delete_is_taken_when_the_workspace_deleted_some_of_it() -> Result<(), anyhow::Error> {
        let (mut three_way, _, clean_files) = merged(&base_tree(), &base_tree().without("b/d"), &base_tree().without("b")).await?;
        let workspace = three_way.workspace_ids().await?;
        assert_eq!(clean_files, [delete("b", workspace["b"], true), delete("b/c.txt", workspace["b/c.txt"], false)]);
        Ok(())
    }

    /// The workspace's `b` has a new FileId, as something in it was deleted, but it's still a folder, so the incoming
    /// side changing it into a file is clean, and what's left in it is deleted.
    #[tokio::test]
    async fn a_folder_changed_into_a_file_is_taken_when_the_workspace_deleted_some_of_it() -> Result<(), anyhow::Error> {
        let (mut three_way, conflicts, clean_files) = merged(&base_tree(), &base_tree().without("b/d"), &base_tree().without("b").file("b", "b")).await?;
        let (workspace, incoming) = (three_way.workspace_ids().await?, three_way.incoming_ids().await?);
        assert_ne!(workspace["b"], three_way.ancestor_ids().await?["b"]);
        assert_eq!(conflicts, []);
        assert_eq!(clean_files, [changed("b", incoming["b"], false), delete("b/c.txt", workspace["b/c.txt"], false)]);
        Ok(())
    }

    /// The incoming side changed `b` into a file, but the workspace has something of its own in it, which replacing
    /// the folder would lose: like a folder delete, the change is skipped, and what the workspace left as it was is
    /// still deleted.
    #[tokio::test]
    async fn a_folder_changed_into_a_file_is_skipped_while_the_workspace_changed_something_in_it() -> Result<(), anyhow::Error> {
        let (mut three_way, _, clean_files) = merged(&base_tree(), &base_tree().file("b/d/e.txt", "workspace"), &base_tree().without("b").file("b", "b")).await?;
        let workspace = three_way.workspace_ids().await?;
        assert_eq!(clean_files, [delete("b/c.txt", workspace["b/c.txt"], false)]);
        Ok(())
    }

    #[tokio::test]
    async fn a_folder_changed_into_a_file_is_skipped_while_the_workspace_added_something_in_it() -> Result<(), anyhow::Error> {
        let (mut three_way, _, clean_files) = merged(&base_tree(), &base_tree().file("b/new.txt", "new"), &base_tree().without("b").file("b", "b")).await?;
        let workspace = three_way.workspace_ids().await?;
        assert_eq!(clean_files, [
            delete("b/c.txt", workspace["b/c.txt"], false),
            delete("b/d", workspace["b/d"], true),
            delete("b/d/e.txt", workspace["b/d/e.txt"], false),
        ]);
        Ok(())
    }

    /// Writing `f.txt/x.txt` would need `f.txt` to be a folder, but the workspace's side made it a file of its own.
    #[tokio::test]
    async fn an_add_under_a_file_the_workspace_changed_is_skipped() -> Result<(), anyhow::Error> {
        let (_, conflicts, clean_files) = merged(
            &base_tree(),
            &base_tree().file("f.txt", "workspace"),
            &base_tree().without("f.txt").file("f.txt/x.txt", "x").file("f.txt/sub/y.txt", "y"),
        ).await?;
        assert_eq!((conflicts, clean_files), (vec![], vec![]));
        Ok(())
    }

    #[tokio::test]
    async fn an_add_under_a_file_the_workspace_added_is_skipped() -> Result<(), anyhow::Error> {
        let (_, conflicts, clean_files) = merged(&base_tree(), &base_tree().file("new", "workspace"), &base_tree().file("new/x.txt", "x")).await?;
        assert_eq!((conflicts, clean_files), (vec![], vec![]));
        Ok(())
    }

    #[tokio::test]
    async fn an_add_in_a_folder_the_workspace_changed_into_a_file_is_skipped() -> Result<(), anyhow::Error> {
        let (mut three_way, _, clean_files) = merged(
            &base_tree(),
            &base_tree().without("b/d").file("b/d", "workspace"),
            &base_tree().file("b/d/new.txt", "new").file("b/new.txt", "new"),
        ).await?;
        let incoming = three_way.incoming_ids().await?;
        assert_eq!(clean_files, [add("b/new.txt", incoming["b/new.txt"], false)]);
        Ok(())
    }

    #[tokio::test]
    async fn an_add_in_a_folder_both_sides_added_is_taken() -> Result<(), anyhow::Error> {
        let (mut three_way, _, clean_files) = merged(&base_tree(), &base_tree().file("new/x.txt", "x"), &base_tree().file("new/y.txt", "y")).await?;
        let incoming = three_way.incoming_ids().await?;
        assert_eq!(clean_files, [add("new/y.txt", incoming["new/y.txt"], false)]);
        Ok(())
    }

    #[tokio::test]
    async fn clean_files_are_sorted_by_path() -> Result<(), anyhow::Error> {
        let ancestor = (0..20).fold(base_tree(), |tree, i| tree.file(&format!("old/{i:02}.txt"), "old").file(&format!("same/{i:02}.txt"), "same"));
        let incoming = (0..20).fold(ancestor.clone().without("old"), |tree, i| {
            tree.file(&format!("new/{i:02}.txt"), "new").file(&format!("same/{i:02}.txt"), "changed")
        });
        let (_, _, clean_files) = merged(&ancestor, &ancestor, &incoming).await?;

        let paths = clean_files.iter().map(|clean_file| clean_file.path.clone()).collect::<Vec<_>>();
        let mut sorted = paths.clone();
        sorted.sort();
        // `old` and `new` with 20 files each, and the 20 changed files in `same`
        assert_eq!(paths.len(), 62, "{paths:?}");
        assert_eq!(paths, sorted);
        Ok(())
    }

    #[tokio::test]
    async fn conflicts_and_clean_files_together() -> Result<(), anyhow::Error> {
        let (mut three_way, conflicts, clean_files) = merged(
            &base_tree(),
            &base_tree().file("a.txt", "workspace").file("b/c.txt", "workspace"),
            &base_tree().file("a.txt", "incoming").without("b/d").file("g.txt", "g"),
        ).await?;
        let (ancestor, workspace, incoming) = (three_way.ancestor_ids().await?, three_way.workspace_ids().await?, three_way.incoming_ids().await?);

        assert_eq!(conflicts, [conflict("a.txt", workspace["a.txt"], ancestor["a.txt"], incoming["a.txt"])]);
        assert_eq!(clean_files, [
            delete("b/d", workspace["b/d"], true),
            delete("b/d/e.txt", workspace["b/d/e.txt"], false),
            add("g.txt", incoming["g.txt"], false),
        ]);
        Ok(())
    }
}
