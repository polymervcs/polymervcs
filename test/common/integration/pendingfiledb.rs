//! The `PendingFile` helpers that read the workspace database or the repository: the pending files under a folder
//! (`get_descendants`), whether anything is pending (`has_any`), the committed path of a renamed item
//! (`renamed_from`) and of a path in renamed folders (`unrename`, `committed_path`), and what a path is in the commit or
//! the merge that pending changes are made on top of (`base_file_id`).
//!
//! Renames are in place: a pending rename names the committed file or folder it was renamed from, and keeps the folder
//! of its new path. A path inside renamed folders gets its committed path by undoing each folder's rename, innermost
//! first.

use std::collections::{BTreeMap, HashMap};

use anyhow::Context;
use common::{
    db::{
        blob::BlobId,
        file::{FileEntry, FileId},
        manytomany::ancestry::Ancestry,
        onetomany::branchparents::Parent,
    },
    paths::RepoPath,
    testing::{TestRepo, Tree, TreeEntry, in_memory_workspace_db, sorted, rp},
    workspace::{
        manytomany::pendingfile::{PendingFile, PendingFileType},
        mergedfile::{MergedFile, MergedFileType},
        workspace::{Workspace, WorkspaceId},
    },
};
use rstest::rstest;
use uuid::Uuid;

const FILE: bool = false;
const DIR: bool = true;

fn tree() -> Tree {
    Tree::new()
        .file("a/b/c.txt", "c")
        .file("a/b/d.txt", "d")
        .file("a/e.txt", "e")
        .file("f.txt", "f")
        .file("dir/x.txt", "x")
        .file("dir2/y.txt", "y")
        .dir("empty")
}

/// A file ID no `CommittedFile` has
fn unknown_id() -> FileId {
    FileId(Uuid::from_u128(0xdead))
}

/// A repository with `tree()` committed on `main`, and an in-memory workspace database with nothing pending
struct Fixture {
    repo: TestRepo,
    workspace_db: toasty::Db,
    /// The committed tree's root, which pending changes are made on top of
    root: Ancestry,
    /// The `FileId` of each committed path
    ids: BTreeMap<String, FileId>,
}

impl Fixture {
    async fn new() -> Result<Self, anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let commit_id = repo.commit(repo.main, &tree()).await?;
        let ids = repo.file_ids(commit_id).await?;
        let root = Ancestry::get_working_root(&mut repo.db, &Parent::Commit(commit_id)).await?.context("No working root")?;
        let workspace_db = in_memory_workspace_db(&repo).await?;
        Ok(Self { repo, workspace_db, root, ids })
    }

    fn id(&self, committed_path: &str) -> FileId {
        self.ids[committed_path]
    }

    async fn add(&mut self, path: &str, pending_file_type: PendingFileType, is_dir: bool) -> Result<(), anyhow::Error> {
        toasty::create!(PendingFile {
            path: rp(path),
            pending_file_type,
            is_dir,
            to_be_committed: true,
            workspace_id: WorkspaceId::default(),
        }).exec(&mut self.workspace_db).await?;
        Ok(())
    }

    /// `path` pending as renamed from `committed_path`
    async fn rename(&mut self, path: &str, committed_path: &str) -> Result<(), anyhow::Error> {
        let is_dir = !matches!(tree().get(committed_path), Some(TreeEntry::File(_)));
        self.add(path, PendingFileType::Renamed { renamed_file_id: self.id(committed_path) }, is_dir).await
    }

    /// `PendingFile::renames` of pending renames to the given committed paths
    fn renames(&self, renames: &[(&str, &str)]) -> HashMap<RepoPath, FileId> {
        renames.iter().map(|&(path, committed_path)| (rp(path), self.id(committed_path))).collect()
    }

    async fn descendants(&mut self, folder: &str) -> Result<Vec<RepoPath>, anyhow::Error> {
        let descendants = PendingFile::get_descendants(&mut self.workspace_db, &rp(folder)).await?;
        Ok(sorted(descendants.into_iter().map(|pending_file| pending_file.path)))
    }

    async fn committed_path(&mut self, path: &str) -> Result<RepoPath, anyhow::Error> {
        PendingFile::committed_path(&mut self.workspace_db, &mut self.repo.db, &rp(path)).await
    }

    async fn base_file_id(&mut self, merged_files: &[MergedFile], path: &str) -> Result<Option<FileId>, anyhow::Error> {
        PendingFile::base_file_id(&mut self.workspace_db, &mut self.repo.db, Some(&self.root), merged_files, &rp(path)).await
    }

    /// Removes the `Workspace` row, as in a workspace database that was never set up
    async fn remove_workspace(&mut self) -> Result<(), anyhow::Error> {
        Workspace::all().delete().exec(&mut self.workspace_db).await?;
        Ok(())
    }
}

mod get_descendants {
    use super::*;

    async fn with_pending() -> Result<Fixture, anyhow::Error> {
        let mut fx = Fixture::new().await?;
        fx.add("dir", PendingFileType::Changed { changed_file_id: fx.id("dir") }, DIR).await?;
        fx.add("dir/x.txt", PendingFileType::Delete { delete_file_id: fx.id("dir/x.txt") }, FILE).await?;
        fx.add("dir/new", PendingFileType::Add, DIR).await?;
        fx.add("dir/new/deep.txt", PendingFileType::Add, FILE).await?;
        // Beside `dir`, with names that start the same
        fx.add("dir2/z.txt", PendingFileType::Add, FILE).await?;
        fx.add("dir-x.txt", PendingFileType::Add, FILE).await?;
        fx.add("dirt.txt", PendingFileType::Add, FILE).await?;
        // A folder named `dir` elsewhere
        fx.add("a/dir/q.txt", PendingFileType::Add, FILE).await?;
        fx.add("a/b/n.txt", PendingFileType::Add, FILE).await?;
        fx.add("f.txt", PendingFileType::Changed { changed_file_id: fx.id("f.txt") }, FILE).await?;
        Ok(fx)
    }

    #[rstest]
    #[case::at_any_depth("dir", &["dir/new", "dir/new/deep.txt", "dir/x.txt"])]
    #[case::a_nested_folder("dir/new", &["dir/new/deep.txt"])]
    #[case::a_folder_not_pending_itself("a", &["a/b/n.txt", "a/dir/q.txt"])]
    #[case::a_file("f.txt", &[])]
    #[case::a_file_in_a_folder("dir/x.txt", &[])]
    #[case::a_path_not_there("missing", &[])]
    #[case::the_start_of_a_name("di", &[])]
    #[case::other_case("DIR", &[])]
    #[case::a_trailing_slash("dir/", &[])]
    // Everything is under the root, which is never pending itself
    #[case::the_root("", &["a/b/n.txt", "a/dir/q.txt", "dir", "dir/new", "dir/new/deep.txt", "dir/x.txt", "dir-x.txt", "dir2/z.txt", "dirt.txt", "f.txt"])]
    #[tokio::test]
    async fn only_what_is_under_the_folder(#[case] folder: &str, #[case] expected: &[&str]) -> Result<(), anyhow::Error> {
        let mut fx = with_pending().await?;
        assert_eq!(fx.descendants(folder).await?, expected);
        Ok(())
    }

    #[tokio::test]
    async fn gives_the_rows_as_saved() -> Result<(), anyhow::Error> {
        let mut fx = Fixture::new().await?;
        let renamed_file_id = fx.id("a/b/c.txt");
        toasty::create!(PendingFile {
            path: rp("a/b/c2.txt"),
            pending_file_type: PendingFileType::Renamed { renamed_file_id },
            is_dir: false,
            to_be_committed: false,
            workspace_id: WorkspaceId::default(),
        }).exec(&mut fx.workspace_db).await?;

        let descendants = PendingFile::get_descendants(&mut fx.workspace_db, &rp("a")).await?;
        assert_eq!(descendants.len(), 1);
        let pending_file = &descendants[0];
        assert_eq!(
            (pending_file.path.to_slash().as_str(), &pending_file.pending_file_type, pending_file.is_dir, pending_file.to_be_committed),
            ("a/b/c2.txt", &PendingFileType::Renamed { renamed_file_id }, false, false),
        );
        Ok(())
    }

    /// Only `/` separates names: elsewhere than Windows, `\` can be part of one
    #[tokio::test]
    async fn a_backslash_is_part_of_a_name() -> Result<(), anyhow::Error> {
        let mut fx = Fixture::new().await?;
        fx.add("dir\\new.txt", PendingFileType::Add, FILE).await?;
        fx.add("dir/new\\deep.txt", PendingFileType::Add, FILE).await?;
        assert_eq!(fx.descendants("dir").await?, ["dir/new\\deep.txt"]);
        assert!(fx.descendants("dir/new").await?.is_empty());
        Ok(())
    }

    #[tokio::test]
    async fn nothing_pending() -> Result<(), anyhow::Error> {
        let mut fx = Fixture::new().await?;
        assert!(fx.descendants("a").await?.is_empty());
        Ok(())
    }

    #[tokio::test]
    async fn needs_the_workspace_row() -> Result<(), anyhow::Error> {
        let mut fx = with_pending().await?;
        fx.remove_workspace().await?;
        assert!(PendingFile::get_descendants(&mut fx.workspace_db, &rp("dir")).await.is_err());
        Ok(())
    }
}

mod has_any {
    use super::*;

    #[tokio::test]
    async fn not_with_nothing_pending() -> Result<(), anyhow::Error> {
        let mut fx = Fixture::new().await?;
        assert!(!PendingFile::has_any(&mut fx.workspace_db).await?);
        Ok(())
    }

    #[rstest]
    #[case::add(PendingFileType::Add)]
    #[case::changed(PendingFileType::Changed { changed_file_id: FileId::default() })]
    #[case::renamed(PendingFileType::Renamed { renamed_file_id: FileId::default() })]
    #[case::renamed_and_changed(PendingFileType::RenamedAndChanged { renamed_and_changed_file_id: FileId::default() })]
    #[case::delete(PendingFileType::Delete { delete_file_id: FileId::default() })]
    #[tokio::test]
    async fn any_one_pending_file(#[case] pending_file_type: PendingFileType, #[values(true, false)] to_be_committed: bool) -> Result<(), anyhow::Error> {
        let mut fx = Fixture::new().await?;
        toasty::create!(PendingFile {
            path: rp("a.txt"),
            pending_file_type,
            is_dir: false,
            to_be_committed,
            workspace_id: WorkspaceId::default(),
        }).exec(&mut fx.workspace_db).await?;
        assert!(PendingFile::has_any(&mut fx.workspace_db).await?);
        Ok(())
    }

    #[tokio::test]
    async fn many_pending_files() -> Result<(), anyhow::Error> {
        let mut fx = Fixture::new().await?;
        for i in 0..5 {
            fx.add(&format!("{i}.txt"), PendingFileType::Add, FILE).await?;
        }
        assert!(PendingFile::has_any(&mut fx.workspace_db).await?);
        Ok(())
    }

    #[tokio::test]
    async fn not_once_they_are_gone() -> Result<(), anyhow::Error> {
        let mut fx = Fixture::new().await?;
        fx.add("a.txt", PendingFileType::Add, FILE).await?;
        fx.add("b.txt", PendingFileType::Add, FILE).await?;
        PendingFile::all().delete().exec(&mut fx.workspace_db).await?;
        assert!(!PendingFile::has_any(&mut fx.workspace_db).await?);
        Ok(())
    }

    #[tokio::test]
    async fn needs_the_workspace_row() -> Result<(), anyhow::Error> {
        let mut fx = Fixture::new().await?;
        fx.remove_workspace().await?;
        assert!(PendingFile::has_any(&mut fx.workspace_db).await.is_err());
        Ok(())
    }
}

mod renamed_from {
    use super::*;

    #[rstest]
    #[case::at_the_top("g.txt", "f.txt", "f.txt")]
    #[case::in_a_folder("a/e2.txt", "a/e.txt", "a/e.txt")]
    #[case::a_folder("a/b2", "a/b", "a/b")]
    #[case::a_longer_name("a/a-much-longer-name.txt", "a/e.txt", "a/e.txt")]
    #[case::the_same_name("a/e.txt", "a/e.txt", "a/e.txt")]
    // Only the name comes from the committed path: the folders are the path's own, whose renames `unrename` undoes
    #[case::in_a_renamed_folder("x/c2.txt", "a/b/c.txt", "x/c.txt")]
    #[case::from_a_folder_to_the_top("top.txt", "a/b/c.txt", "c.txt")]
    #[case::from_the_top_to_a_folder("a/b/g.txt", "f.txt", "a/b/f.txt")]
    // Only `/` separates names: elsewhere than Windows, `\` can be part of one
    #[case::a_name_with_backslashes("a\\b\\c2.txt", "a/b/c.txt", "c.txt")]
    #[case::in_a_folder_with_a_backslash("a\\b/c2.txt", "a/b/c.txt", "a\\b/c.txt")]
    #[tokio::test]
    async fn the_path_with_the_committed_name(#[case] path: &str, #[case] committed_path: &str, #[case] expected: &str) -> Result<(), anyhow::Error> {
        let mut fx = Fixture::new().await?;
        let renamed_file_id = fx.id(committed_path);
        assert_eq!(PendingFile::renamed_from(&mut fx.repo.db, &rp(path), &renamed_file_id).await?, expected);
        Ok(())
    }

    #[tokio::test]
    async fn a_file_id_with_no_path_is_an_error() -> Result<(), anyhow::Error> {
        let mut fx = Fixture::new().await?;
        let err = PendingFile::renamed_from(&mut fx.repo.db, &rp("a/e2.txt"), &unknown_id()).await.unwrap_err();
        assert_eq!(err.to_string(), format!("CommittedFile {:?} not found", unknown_id()));
        Ok(())
    }
}

mod unrename {
    use super::*;

    #[rstest]
    #[case::no_renames("a/b/c.txt", &[], "a/b/c.txt")]
    #[case::the_path_itself("a/b/c2.txt", &[("a/b/c2.txt", "a/b/c.txt")], "a/b/c.txt")]
    #[case::a_renamed_folder_itself("top", &[("top", "dir")], "dir")]
    #[case::in_a_renamed_folder("a/q/c.txt", &[("a/q", "a/b")], "a/b/c.txt")]
    #[case::added_in_a_renamed_folder("top/new.txt", &[("top", "dir")], "dir/new.txt")]
    #[case::the_outer_of_two_folders("top/b/c.txt", &[("top", "a")], "a/b/c.txt")]
    #[case::the_inner_of_two_folders("a/inner/c.txt", &[("a/inner", "a/b")], "a/b/c.txt")]
    // Names of other lengths, so undoing the outer rename first would cut the path in the wrong place
    #[case::both_folders("top/inner/c.txt", &[("top", "a"), ("top/inner", "a/b")], "a/b/c.txt")]
    #[case::both_folders_and_the_file("top/inner/c-renamed.txt", &[("top", "a"), ("top/inner", "a/b"), ("top/inner/c-renamed.txt", "a/b/c.txt")], "a/b/c.txt")]
    #[case::shorter_names("t/i/c.txt", &[("t", "a"), ("t/i", "a/b")], "a/b/c.txt")]
    // Only `/` separates names: elsewhere than Windows, `\` can be part of one
    #[case::a_name_starting_like_a_renamed_folder_and_a_backslash("top\\inner\\c.txt", &[("top", "a")], "top\\inner\\c.txt")]
    #[tokio::test]
    async fn undoes_the_renames_on_the_path(#[case] path: &str, #[case] renames: &[(&str, &str)], #[case] expected: &str) -> Result<(), anyhow::Error> {
        let mut fx = Fixture::new().await?;
        let renames = fx.renames(renames);
        assert_eq!(PendingFile::unrename(&mut fx.repo.db, &rp(path), &renames).await?, expected);
        Ok(())
    }

    #[rstest]
    #[case::a_sibling("a/b/c.txt", &[("a/b2", "a/b"), ("a/b/c2.txt", "a/b/c.txt")])]
    #[case::a_name_starting_the_same("a/bb/c.txt", &[("a/b", "a/b")])]
    #[case::under_the_path("a", &[("a/b2", "a/b")])]
    #[case::the_same_name_elsewhere("dir/b/c.txt", &[("a/b", "a/b")])]
    #[tokio::test]
    async fn ignores_renames_not_on_the_path(#[case] path: &str, #[case] renames: &[(&str, &str)]) -> Result<(), anyhow::Error> {
        let mut fx = Fixture::new().await?;
        let renames = fx.renames(renames);
        assert_eq!(PendingFile::unrename(&mut fx.repo.db, &rp(path), &renames).await?, path);
        Ok(())
    }

    #[tokio::test]
    async fn a_rename_on_the_path_with_no_file_path_is_an_error() -> Result<(), anyhow::Error> {
        let mut fx = Fixture::new().await?;
        let renames = HashMap::from([(rp("top"), unknown_id())]);
        let err = PendingFile::unrename(&mut fx.repo.db, &rp("top/c.txt"), &renames).await.unwrap_err();
        assert_eq!(err.to_string(), format!("CommittedFile {:?} not found", unknown_id()));
        Ok(())
    }

    #[tokio::test]
    async fn a_rename_off_the_path_is_never_read() -> Result<(), anyhow::Error> {
        let mut fx = Fixture::new().await?;
        let renames = HashMap::from([(rp("elsewhere"), unknown_id())]);
        assert_eq!(PendingFile::unrename(&mut fx.repo.db, &rp("top/c.txt"), &renames).await?, "top/c.txt");
        Ok(())
    }
}

mod committed_path {
    use super::*;

    #[rstest]
    #[case::a_committed_file("a/b/c.txt")]
    #[case::a_committed_folder("a/b")]
    #[case::a_path_not_there("new/x.txt")]
    #[case::the_root("")]
    #[tokio::test]
    async fn is_the_path_with_nothing_pending(#[case] path: &str) -> Result<(), anyhow::Error> {
        let mut fx = Fixture::new().await?;
        assert_eq!(fx.committed_path(path).await?, path);
        Ok(())
    }

    #[tokio::test]
    async fn undoes_the_renames_of_the_folders_above() -> Result<(), anyhow::Error> {
        let mut fx = Fixture::new().await?;
        fx.rename("top", "a").await?;
        fx.rename("top/inner", "a/b").await?;
        fx.add("top/new", PendingFileType::Add, DIR).await?;
        assert_eq!(fx.committed_path("top/inner/c.txt").await?, "a/b/c.txt");
        assert_eq!(fx.committed_path("top/inner").await?, "a/inner");
        assert_eq!(fx.committed_path("top/e.txt").await?, "a/e.txt");
        assert_eq!(fx.committed_path("top/new/x.txt").await?, "a/new/x.txt");
        assert_eq!(fx.committed_path("top/inner/new/deep/x.txt").await?, "a/b/new/deep/x.txt");
        Ok(())
    }

    // Its callers look up the path's own pending file first
    #[tokio::test]
    async fn keeps_the_path_s_own_rename() -> Result<(), anyhow::Error> {
        let mut fx = Fixture::new().await?;
        fx.rename("a/e2.txt", "a/e.txt").await?;
        fx.rename("top", "dir").await?;
        fx.rename("top/x2.txt", "dir/x.txt").await?;
        assert_eq!(fx.committed_path("a/e2.txt").await?, "a/e2.txt");
        assert_eq!(fx.committed_path("top").await?, "top");
        assert_eq!(fx.committed_path("top/x2.txt").await?, "dir/x2.txt");
        Ok(())
    }

    #[tokio::test]
    async fn a_renamed_and_changed_folder_counts_as_renamed() -> Result<(), anyhow::Error> {
        let mut fx = Fixture::new().await?;
        fx.add("top", PendingFileType::RenamedAndChanged { renamed_and_changed_file_id: fx.id("dir") }, DIR).await?;
        assert_eq!(fx.committed_path("top/x.txt").await?, "dir/x.txt");
        Ok(())
    }

    #[tokio::test]
    async fn other_pending_folders_change_nothing() -> Result<(), anyhow::Error> {
        let mut fx = Fixture::new().await?;
        fx.add("a", PendingFileType::Changed { changed_file_id: fx.id("a") }, DIR).await?;
        fx.add("a/b", PendingFileType::Delete { delete_file_id: fx.id("a/b") }, DIR).await?;
        fx.add("new", PendingFileType::Add, DIR).await?;
        assert_eq!(fx.committed_path("a/b/c.txt").await?, "a/b/c.txt");
        assert_eq!(fx.committed_path("new/x.txt").await?, "new/x.txt");
        Ok(())
    }

    #[tokio::test]
    async fn renames_not_above_the_path_change_nothing() -> Result<(), anyhow::Error> {
        let mut fx = Fixture::new().await?;
        fx.rename("top", "dir").await?;
        fx.rename("a/b2", "a/b").await?;
        assert_eq!(fx.committed_path("top2/x.txt").await?, "top2/x.txt");
        assert_eq!(fx.committed_path("to/x.txt").await?, "to/x.txt");
        assert_eq!(fx.committed_path("a/b/c.txt").await?, "a/b/c.txt");
        assert_eq!(fx.committed_path("a").await?, "a");
        Ok(())
    }

    #[tokio::test]
    async fn a_folder_renamed_from_a_file_id_with_no_committed_file_is_an_error() -> Result<(), anyhow::Error> {
        let mut fx = Fixture::new().await?;
        fx.add("top", PendingFileType::Renamed { renamed_file_id: unknown_id() }, DIR).await?;
        let err = fx.committed_path("top/x.txt").await.unwrap_err();
        assert_eq!(err.to_string(), format!("CommittedFile {:?} not found", unknown_id()));
        // Not read for a path outside it
        assert_eq!(fx.committed_path("a/x.txt").await?, "a/x.txt");
        Ok(())
    }
}

mod base_file_id {
    use super::*;

    fn merged_id(n: u128) -> FileId {
        FileId(Uuid::from_u128(0x1000 + n))
    }

    fn merged_file(path: &str, merged_file_type: MergedFileType, is_dir: bool) -> MergedFile {
        let entry = match (&merged_file_type, is_dir) {
            (MergedFileType::Delete { .. }, _) => None,
            (_, DIR) => Some(FileEntry::Directory),
            (_, FILE) => Some(FileEntry::File(vec![BlobId::new(path.as_bytes())])),
        };
        MergedFile { path: rp(path), merged_file_type, is_dir, resolution: None, entry, pre_merge: None }
    }

    #[rstest]
    #[case::a_file("f.txt")]
    #[case::a_file_in_a_folder("a/b/c.txt")]
    #[case::a_folder("a/b")]
    #[case::an_empty_folder("empty")]
    #[tokio::test]
    async fn an_unmerged_path_is_the_committed_file(#[case] path: &str) -> Result<(), anyhow::Error> {
        let mut fx = Fixture::new().await?;
        assert_eq!(fx.base_file_id(&[], path).await?, Some(fx.id(path)));
        Ok(())
    }

    #[rstest]
    #[case::not_there("missing.txt")]
    #[case::in_a_folder_not_there("new/x.txt")]
    #[case::other_case("F.txt")]
    #[tokio::test]
    async fn an_unmerged_path_not_committed_has_none(#[case] path: &str) -> Result<(), anyhow::Error> {
        let mut fx = Fixture::new().await?;
        assert_eq!(fx.base_file_id(&[], path).await?, None);
        Ok(())
    }

    #[tokio::test]
    async fn an_unmerged_path_in_renamed_folders_is_the_file_at_its_committed_path() -> Result<(), anyhow::Error> {
        let mut fx = Fixture::new().await?;
        fx.rename("top", "a").await?;
        fx.rename("top/inner", "a/b").await?;
        assert_eq!(fx.base_file_id(&[], "top/inner/c.txt").await?, Some(fx.id("a/b/c.txt")));
        assert_eq!(fx.base_file_id(&[], "top/e.txt").await?, Some(fx.id("a/e.txt")));
        assert_eq!(fx.base_file_id(&[], "top/inner/new.txt").await?, None);
        Ok(())
    }

    // Bases are found by committed path, so something put where a renamed item was is a change of what was committed
    // there, as the commit treats it (it builds the new tree by path)
    #[tokio::test]
    async fn the_old_place_of_a_renamed_item_still_has_its_committed_file() -> Result<(), anyhow::Error> {
        let mut fx = Fixture::new().await?;
        fx.rename("g.txt", "f.txt").await?;
        fx.rename("top", "a").await?;
        fx.rename("top/inner", "a/b").await?;
        assert_eq!(fx.base_file_id(&[], "f.txt").await?, Some(fx.id("f.txt")));
        // `top/b` is where `a/b` was before it was renamed to `top/inner`
        assert_eq!(fx.base_file_id(&[], "top/b/c.txt").await?, Some(fx.id("a/b/c.txt")));
        assert_eq!(fx.base_file_id(&[], "a/e.txt").await?, Some(fx.id("a/e.txt")));
        Ok(())
    }

    // Its callers look up the path's own pending file first
    #[tokio::test]
    async fn a_path_s_own_rename_is_not_undone() -> Result<(), anyhow::Error> {
        let mut fx = Fixture::new().await?;
        fx.rename("a/e2.txt", "a/e.txt").await?;
        fx.rename("top", "dir").await?;
        assert_eq!(fx.base_file_id(&[], "a/e2.txt").await?, None);
        assert_eq!(fx.base_file_id(&[], "top").await?, None);
        Ok(())
    }

    #[tokio::test]
    async fn nothing_without_a_working_root() -> Result<(), anyhow::Error> {
        let mut fx = Fixture::new().await?;
        let base_file_id = PendingFile::base_file_id(&mut fx.workspace_db, &mut fx.repo.db, None, &[], &rp("f.txt")).await?;
        assert_eq!(base_file_id, None);
        Ok(())
    }

    #[rstest]
    #[case::added(MergedFileType::Add { added_file_id: merged_id(1) }, "new.txt")]
    #[case::changed(MergedFileType::Changed { changed_file_id: merged_id(2) }, "f.txt")]
    #[case::changed_in_a_folder(MergedFileType::Changed { changed_file_id: merged_id(3) }, "a/b/c.txt")]
    #[tokio::test]
    async fn a_merged_path_is_the_merged_file(#[case] merged_file_type: MergedFileType, #[case] path: &str) -> Result<(), anyhow::Error> {
        let mut fx = Fixture::new().await?;
        let expected = merged_file_type.file_id();
        let merged_files = [merged_file(path, merged_file_type, FILE), merged_file("a/e.txt", MergedFileType::Add { added_file_id: merged_id(9) }, FILE)];
        assert_eq!(fx.base_file_id(&merged_files, path).await?, Some(expected));
        // With or without a working root
        let base_file_id = PendingFile::base_file_id(&mut fx.workspace_db, &mut fx.repo.db, None, &merged_files, &rp(path)).await?;
        assert_eq!(base_file_id, Some(expected));
        Ok(())
    }

    #[tokio::test]
    async fn a_merged_folder_is_the_merged_folder_and_what_is_under_it_the_committed_files() -> Result<(), anyhow::Error> {
        let mut fx = Fixture::new().await?;
        let merged_files = [merged_file("a/b", MergedFileType::Changed { changed_file_id: merged_id(1) }, DIR)];
        assert_eq!(fx.base_file_id(&merged_files, "a/b").await?, Some(merged_id(1)));
        assert_eq!(fx.base_file_id(&merged_files, "a/b/c.txt").await?, Some(fx.id("a/b/c.txt")));
        Ok(())
    }

    #[tokio::test]
    async fn a_path_the_merge_deleted_has_none() -> Result<(), anyhow::Error> {
        let mut fx = Fixture::new().await?;
        let merged_files = [merged_file("f.txt", MergedFileType::Delete { delete_file_id: fx.id("f.txt") }, FILE)];
        assert_eq!(fx.base_file_id(&merged_files, "f.txt").await?, None);
        Ok(())
    }

    #[tokio::test]
    async fn a_merged_file_with_no_entry_counts_as_deleted() -> Result<(), anyhow::Error> {
        let mut fx = Fixture::new().await?;
        let merged_files = [MergedFile { entry: None, ..merged_file("f.txt", MergedFileType::Changed { changed_file_id: merged_id(1) }, FILE) }];
        assert_eq!(fx.base_file_id(&merged_files, "f.txt").await?, None);
        Ok(())
    }

    #[tokio::test]
    async fn a_path_in_a_folder_the_merge_deleted_has_none() -> Result<(), anyhow::Error> {
        let mut fx = Fixture::new().await?;
        let merged_files = [merged_file("a/b", MergedFileType::Delete { delete_file_id: fx.id("a/b") }, DIR)];
        assert_eq!(fx.base_file_id(&merged_files, "a/b/c.txt").await?, None);
        assert_eq!(fx.base_file_id(&merged_files, "a/b/new.txt").await?, None);
        // Beside it, the committed files
        assert_eq!(fx.base_file_id(&merged_files, "a/e.txt").await?, Some(fx.id("a/e.txt")));
        assert_eq!(fx.base_file_id(&merged_files, "a").await?, Some(fx.id("a")));
        Ok(())
    }

    #[tokio::test]
    async fn other_merged_paths_leave_an_unmerged_path_as_committed() -> Result<(), anyhow::Error> {
        let mut fx = Fixture::new().await?;
        let merged_files = [
            merged_file("a/b/d.txt", MergedFileType::Changed { changed_file_id: merged_id(1) }, FILE),
            merged_file("a/b2", MergedFileType::Add { added_file_id: merged_id(2) }, DIR),
            merged_file("dir2", MergedFileType::Delete { delete_file_id: fx.id("dir2") }, DIR),
        ];
        assert_eq!(fx.base_file_id(&merged_files, "a/b/c.txt").await?, Some(fx.id("a/b/c.txt")));
        assert_eq!(fx.base_file_id(&merged_files, "dir/x.txt").await?, Some(fx.id("dir/x.txt")));
        Ok(())
    }

    #[tokio::test]
    async fn a_merged_path_is_not_looked_up_through_renames() -> Result<(), anyhow::Error> {
        let mut fx = Fixture::new().await?;
        fx.add("top", PendingFileType::Renamed { renamed_file_id: unknown_id() }, DIR).await?;
        let merged_files = [merged_file("top/x.txt", MergedFileType::Changed { changed_file_id: merged_id(1) }, FILE)];
        assert_eq!(fx.base_file_id(&merged_files, "top/x.txt").await?, Some(merged_id(1)));
        // An unmerged path in it is
        assert!(fx.base_file_id(&merged_files, "top/y.txt").await.is_err());
        Ok(())
    }
}
