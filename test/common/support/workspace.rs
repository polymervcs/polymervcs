//! `TestWorkspace`, a workspace on disk: a temporary folder with a [`TestRepo`], a workspace database, and the files
//! of the commit the workspace works from.
//!
//! It's laid out like a workspace that `create_workspace` makes: `.pvcs/db/pvcs.db` (the repository),
//! `.pvcs/workspace.db` (the `Workspace` row and the pending files) and `.pvcs/blobs`. The workspace operations open
//! them by path from `ws.dir`, so they see what the fixture and its `repo` write. The fixture builds that state itself,
//! without a server, and writes files without calling the operations that tests check.
//!
//! Its file helpers ([`write`](TestWorkspace::write), [`mkdir`](TestWorkspace::mkdir),
//! [`rename`](TestWorkspace::rename), [`remove`](TestWorkspace::remove)) only change the disk, as a person or an
//! editor would. They don't record pending changes: a test does that with the operation it checks.
//!
//! ```
//! use common::{testing::{TestWorkspace, Tree, rp}, workspace::op::{addfile::add_file, pending::refresh_pending}};
//!
//! # async fn example() -> Result<(), anyhow::Error> {
//! let ws = TestWorkspace::with_tree(&Tree::new().file("a/b.txt", "b").file("c.txt", "c")).await?;
//! ws.write("a/b.txt", "changed")?;
//! ws.mkdir("new")?;
//! add_file(&ws.dir, &ws.path("new"), rp("new")).await?;
//! refresh_pending(&ws.dir).await?;
//! assert_eq!(ws.pending().await?, ["a/b.txt: Changed", "new/: Add"]);
//! # Ok(())
//! # }
//! ```

use std::path::{Path, PathBuf};

use anyhow::{Context, anyhow, bail};
use path_slash::{PathBufExt, PathExt};
use tempfile::TempDir;
use toasty_driver_turso::Turso;

use crate::{
    PVCS_ROOT_DIR,
    auth::validation::serverurl::ServerUrl,
    db::{commit::CommitId, committedfile::CommittedFile, file::FileId, onetomany::branchparents::Parent, op::merge::merge},
    get_workspace,
    migrations::{WORKSPACE_MIGRATIONS, migrate},
    open_workspace_db,
    paths::{RepoPath, blobs_dir, create_workspace_db},
    workspace_models,
    workspace::{
        activemerge::ActiveMerge,
        manytomany::pendingfile::{PendingFile, PendingFileType},
        mergedfile::MergedFileType,
        workspace::{Workspace, WorkspaceId},
    },
};

use super::{TestRepo, Tree, TreeEntry, repo::CLOCK_START};

/// The workspace's server: an address where nothing answers, since tests don't reach a real server. Tests that talk to
/// a mock server point the workspace at it with [`set_server_url`](TestWorkspace::set_server_url).
pub const TEST_SERVER_URL: &str = "127.0.0.1:1";

/// What's on disk in `workspace_dir`, as a tree: everything in the folder but its `.pvcs` folder, as
/// [`TestWorkspace::disk_tree`] gives it, for a workspace the fixture didn't make. Fails on a symbolic link, or a name
/// that isn't UTF-8.
pub fn disk_tree(workspace_dir: &Path) -> Result<Tree, anyhow::Error> {
    let mut tree = Tree::new();
    let mut folders = vec![(workspace_dir.to_path_buf(), String::new())];
    while let Some((absolute_folder, folder)) = folders.pop() {
        for entry in std::fs::read_dir(&absolute_folder)? {
            let entry = entry?;
            let name = entry.file_name().into_string().map_err(|name| anyhow!("{name:?} in {folder:?} isn't UTF-8"))?;
            if folder.is_empty() && name == PVCS_ROOT_DIR { continue; }
            let path = match folder.is_empty() {
                true => name,
                false => format!("{folder}/{name}"),
            };
            let file_type = entry.file_type()?;
            if file_type.is_symlink() {
                bail!("{path} is a symbolic link, which disk_tree doesn't read");
            } else if file_type.is_dir() {
                tree = tree.dir(&path);
                folders.push((entry.path(), path));
            } else {
                tree = tree.file(&path, std::fs::read(entry.path())?);
            }
        }
    }
    Ok(tree)
}

/// A workspace in a temporary folder, deleted when the fixture is dropped.
pub struct TestWorkspace {
    /// The workspace folder, which the operations take as `workspace_dir`. Written with `/`, like the folder the command
    /// line gets from `current_dir`.
    pub dir: PathBuf,
    /// The workspace's repository, in `.pvcs/db/pvcs.db`. The operations open that database themselves, so they see
    /// what's committed with it, and its blobs are in `.pvcs/blobs` for them to read.
    pub repo: TestRepo,
    /// Declared last, so the folder is deleted after `repo` has closed the database in it.
    _temp_dir: TempDir,
}

impl TestWorkspace {
    /// A workspace on `main`, which has no commits yet, so it holds no files.
    pub async fn new() -> Result<Self, anyhow::Error> {
        let temp_dir = tempfile::tempdir()?;
        let dir = PathBuf::from(temp_dir.path().to_slash_lossy().into_owned());
        let repo = TestRepo::in_workspace(&dir).await?;
        std::fs::create_dir_all(blobs_dir(&dir))?;

        let mut workspace_db = create_workspace_db(&dir).await?;
        toasty::create!(Workspace {
            workspace_id: WorkspaceId::ONLY,
            name: repo.workspace_name.clone(),
            user_id: repo.user_id,
            server_url: ServerUrl::try_new(TEST_SERVER_URL)?,
            working_parent: Parent::Branch(repo.main),
            active_merge: None,
            files_matched_at: files_matched_at(),
        }).exec(&mut workspace_db).await?;

        Ok(Self { dir, repo, _temp_dir: temp_dir })
    }

    /// A workspace on `main` after committing `tree` to it, with the tree's files on disk and no pending changes.
    pub async fn with_tree(tree: &Tree) -> Result<Self, anyhow::Error> {
        let mut ws = Self::new().await?;
        let commit_id = ws.repo.commit(ws.repo.main, tree).await?;
        ws.reset_to(Parent::Commit(commit_id)).await?;
        Ok(ws)
    }

    /// [`with_tree`](Self::with_tree) in a folder that ignores case, as file systems usually do on Windows and macOS,
    /// where it fails if the folder doesn't. Elsewhere it's `None`, so a test of names that differ only by case returns
    /// early, unless the temporary folder (`TMPDIR`) ignores case, like a Linux folder with case folding on
    /// (`chattr +F`).
    pub async fn with_tree_ignoring_case(tree: &Tree) -> Result<Option<Self>, anyhow::Error> {
        let ws = Self::with_tree(tree).await?;
        let ignores_case = ws.path(&PVCS_ROOT_DIR.to_uppercase()).exists();
        if cfg!(any(windows, target_os = "macos")) && !ignores_case {
            bail!("{} doesn't ignore case", ws.dir.display());
        }
        Ok(ignores_case.then_some(ws))
    }

    /// Makes the workspace work from `parent` and be clean: no merge, no pending changes, and on disk exactly the
    /// tree of the commit `parent` works from (see [`TestRepo::parent_commit_id`]). Everything else in the folder but
    /// `.pvcs` is deleted, ignored files included.
    pub async fn reset_to(&mut self, parent: Parent) -> Result<(), anyhow::Error> {
        let tree = match self.repo.parent_commit_id(&parent).await? {
            Some(commit_id) => self.repo.tree(commit_id).await?,
            None => Tree::new(),
        };

        let mut workspace_db = open_workspace_db(&self.dir).await?;
        let mut tx = workspace_db.transaction().await?;
        PendingFile::all().delete().exec(&mut tx).await?;
        Workspace::update_by_workspace_id(WorkspaceId::ONLY)
            .working_parent(parent)
            .active_merge(Option::None)
            .files_matched_at(files_matched_at())
            .exec(&mut tx).await?;
        tx.commit().await?;

        for entry in std::fs::read_dir(&self.dir)? {
            let entry = entry?;
            if entry.file_name() != PVCS_ROOT_DIR {
                remove_path(&entry.path())?;
            }
        }
        // Sorted by path, so each folder comes before what's in it
        for (path, entry) in tree.entries() {
            match entry {
                TreeEntry::Dir => self.mkdir(path)?,
                TreeEntry::File(contents) => self.write(path, contents)?,
            }
        }
        Ok(())
    }

    /// The absolute path of `path` in the workspace, written with `/` as the operations take it.
    #[must_use]
    pub fn path(&self, path: &str) -> PathBuf {
        PathBuf::from(self.dir.join(path).to_slash_lossy().into_owned())
    }

    /// Writes a file, creating the folders it's in.
    pub fn write(&self, path: &str, contents: impl AsRef<[u8]>) -> Result<(), anyhow::Error> {
        let absolute_path = self.path(path);
        if let Some(parent) = absolute_path.parent() {
            std::fs::create_dir_all(parent).with_context(|| format!("Couldn't create the folder for {path}"))?;
        }
        std::fs::write(&absolute_path, contents).with_context(|| format!("Couldn't write {path}"))
    }

    /// Creates a folder, and the folders it's in.
    pub fn mkdir(&self, path: &str) -> Result<(), anyhow::Error> {
        std::fs::create_dir_all(self.path(path)).with_context(|| format!("Couldn't create the folder {path}"))
    }

    /// Renames a file or folder, as `std::fs::rename` does: the folder `to` goes in must exist.
    pub fn rename(&self, from: &str, to: &str) -> Result<(), anyhow::Error> {
        std::fs::rename(self.path(from), self.path(to)).with_context(|| format!("Couldn't rename {from} to {to}"))
    }

    /// Deletes a file, or a folder and everything in it.
    pub fn remove(&self, path: &str) -> Result<(), anyhow::Error> {
        remove_path(&self.path(path)).with_context(|| format!("Couldn't delete {path}"))
    }

    /// What's on disk, as a tree: everything in the workspace folder but its `.pvcs` folder. Fails on a symbolic link,
    /// or a name that isn't UTF-8.
    pub fn disk_tree(&self) -> Result<Tree, anyhow::Error> {
        disk_tree(&self.dir)
    }

    /// The `Workspace` row.
    pub async fn workspace(&self) -> Result<Workspace, anyhow::Error> {
        get_workspace(&mut open_workspace_db(&self.dir).await?).await
    }

    /// Points the workspace at `server_url`, such as a mock server's, for operations that talk to its server.
    pub async fn set_server_url(&self, server_url: ServerUrl) -> Result<(), anyhow::Error> {
        Workspace::update_by_workspace_id(WorkspaceId::ONLY)
            .server_url(server_url)
            .exec(&mut open_workspace_db(&self.dir).await?).await?;
        Ok(())
    }

    /// The commit whose tree the workspace works from: its working parent, or the commit its working parent's branch
    /// was made from. `None` on a branch that starts from nothing.
    pub async fn working_commit(&mut self) -> Result<Option<CommitId>, anyhow::Error> {
        let working_parent = self.workspace().await?.working_parent;
        self.repo.parent_commit_id(&working_parent).await
    }

    /// The pending files, sorted by path.
    pub async fn pending_files(&self) -> Result<Vec<PendingFile>, anyhow::Error> {
        let mut pending_files = PendingFile::all().exec(&mut open_workspace_db(&self.dir).await?).await?;
        pending_files.sort_by(|a, b| a.path.cmp(&b.path));
        Ok(pending_files)
    }

    /// The pending files, sorted by path, each described in a line that's easy to compare and to read in a failed
    /// assertion. A folder's path ends in `/`. A rename gives the committed path of what was renamed.
    ///
    /// ```text
    /// a.txt: Add
    /// dir/: Add
    /// b.txt: Changed (not to be committed)
    /// c.txt: Renamed from old/c.txt
    /// d.txt: RenamedAndChanged from d-old.txt
    /// gone/: Delete
    /// ```
    ///
    /// The `FileId`s of changes and deletes aren't shown: use [`pending_files`](Self::pending_files) to check them.
    pub async fn pending(&self) -> Result<Vec<String>, anyhow::Error> {
        let mut db = self.repo.db.clone();
        let mut lines = vec![];
        for pending_file in self.pending_files().await? {
            let slash = if pending_file.is_dir { "/" } else { "" };
            let kind = match pending_file.pending_file_type {
                PendingFileType::Add => "Add".to_string(),
                PendingFileType::Changed { .. } => "Changed".to_string(),
                PendingFileType::Renamed { renamed_file_id } => {
                    format!("Renamed from {}{slash}", renamed_from(&mut db, &pending_file.path, renamed_file_id).await?)
                },
                PendingFileType::RenamedAndChanged { renamed_and_changed_file_id } => {
                    format!("RenamedAndChanged from {}{slash}", renamed_from(&mut db, &pending_file.path, renamed_and_changed_file_id).await?)
                },
                PendingFileType::Delete { .. } => "Delete".to_string(),
            };
            let not_to_be_committed = if pending_file.to_be_committed { "" } else { " (not to be committed)" };
            lines.push(format!("{}{slash}: {kind}{not_to_be_committed}", pending_file.path));
        }
        Ok(lines)
    }

    /// A workspace partway through a merge: `ancestor` committed on `main`, `incoming` committed on a branch named
    /// `incoming` made from it, and `workspace` committed on `main` after `ancestor`. The workspace works from that last
    /// commit, with its files on disk and nothing pending, and has started merging the incoming commit into it (see
    /// [`start_merge`](Self::start_merge)). Gives the incoming commit too.
    pub async fn merging(ancestor: &Tree, workspace: &Tree, incoming: &Tree) -> Result<(Self, CommitId), anyhow::Error> {
        let mut ws = Self::with_tree(ancestor).await?;
        let ancestor_commit = ws.working_commit().await?.ok_or_else(|| anyhow!("No commit"))?;
        let incoming_branch = ws.repo.branch("incoming", Parent::Commit(ancestor_commit)).await?;
        let incoming_commit = ws.repo.commit(incoming_branch, incoming).await?;
        let workspace_commit = ws.repo.commit(ws.repo.main, workspace).await?;
        ws.reset_to(Parent::Commit(workspace_commit)).await?;
        ws.start_merge(incoming_commit).await?;
        Ok((ws, incoming_commit))
    }

    /// Starts merging `from` into the commit the workspace works from, as `merge_from_commit` does once the server has
    /// allowed it and the repository is synced, without either: the `Workspace` row's `active_merge` becomes
    /// `ResolvingMerge`, holding the conflicts and clean files that `db::op::merge::merge` gives, with nothing resolved
    /// or merged yet. The disk and the pending changes are left as they are. Every committed blob is already in
    /// `.pvcs/blobs`, so the merge operations never download one, and never reach the (missing) server.
    pub async fn start_merge(&mut self, from: CommitId) -> Result<(), anyhow::Error> {
        let mut workspace_db = open_workspace_db(&self.dir).await?;
        let Parent::Commit(to) = get_workspace(&mut workspace_db).await?.working_parent else {
            bail!("A merge needs the workspace to work from a commit, not a branch");
        };
        let (conflicts, clean_files) = merge(&mut self.repo.db, &to, &from).await?;
        Workspace::update_by_workspace_id(WorkspaceId::ONLY)
            .active_merge(toasty::Json(Some(ActiveMerge::ResolvingMerge {
                from_commit_id: from,
                conflicts: toasty::Json(conflicts),
                clean_files: toasty::Json(clean_files),
                merged_files: toasty::Json(vec![]),
            })))
            .exec(&mut workspace_db).await?;
        Ok(())
    }

    /// The workspace's merge, if it has one.
    pub async fn active_merge(&self) -> Result<Option<ActiveMerge>, anyhow::Error> {
        Ok(self.workspace().await?.active_merge.0)
    }

    /// The merge's merged files, sorted by path, each described in a line like [`pending`](Self::pending)'s: its path
    /// (ending in `/` for a folder), its kind, and the resolution of a conflict.
    ///
    /// ```text
    /// a.txt: Add
    /// b/: Delete
    /// c.txt: Changed (KeepIncoming)
    /// ```
    ///
    /// Empty without a merge. The `FileId`s and entries aren't shown: use [`active_merge`](Self::active_merge) to check
    /// them.
    pub async fn merged(&self) -> Result<Vec<String>, anyhow::Error> {
        let Some(active_merge) = self.active_merge().await? else { return Ok(vec![]) };
        let mut merged_files = active_merge.merged_files().to_vec();
        merged_files.sort_by(|a, b| a.path.cmp(&b.path));
        Ok(merged_files.iter().map(|merged_file| {
            let slash = if merged_file.is_dir() { "/" } else { "" };
            let kind = match merged_file.merged_file_type {
                MergedFileType::Add { .. } => "Add",
                MergedFileType::Changed { .. } => "Changed",
                MergedFileType::Delete { .. } => "Delete",
            };
            let resolution = merged_file.resolution.map(|resolution| format!(" ({resolution:?})")).unwrap_or_default();
            format!("{}{slash}: {kind}{resolution}", merged_file.path)
        }).collect())
    }
}

/// A workspace database in memory, holding the `Workspace` row of a workspace on `repo`'s `main` and no pending files,
/// for testing what reads it without a workspace folder. Clones of it share it; each call makes a separate one. Pass it
/// with `repo.db` to functions that take a workspace database and a repository database.
pub async fn in_memory_workspace_db(repo: &TestRepo) -> Result<toasty::Db, anyhow::Error> {
    let mut workspace_db = toasty::Db::builder().models(workspace_models()).build(Turso::in_memory()).await?;
    migrate(&workspace_db, &WORKSPACE_MIGRATIONS).await?;
    toasty::create!(Workspace {
        workspace_id: WorkspaceId::ONLY,
        name: repo.workspace_name.clone(),
        user_id: repo.user_id,
        server_url: ServerUrl::try_new(TEST_SERVER_URL)?,
        working_parent: Parent::Branch(repo.main),
        active_merge: None,
        files_matched_at: files_matched_at(),
    }).exec(&mut workspace_db).await?;
    Ok(workspace_db)
}

/// The `Workspace` row's `files_matched_at`: as far back as the fixture's clock starts (see [`CLOCK_START`]), so
/// `refresh_pending` compares the contents of every file a test writes. A test of the modification-time shortcut sets
/// it itself.
fn files_matched_at() -> jiff::Timestamp {
    jiff::Timestamp::now() - CLOCK_START
}

/// The committed path of the file or folder that `path` was renamed from.
async fn renamed_from(db: &mut toasty::Db, path: &RepoPath, renamed_file_id: FileId) -> Result<RepoPath, anyhow::Error> {
    match CommittedFile::filter_by_file_id(renamed_file_id).first().exec(db).await? {
        Some(committed_file) => Ok(committed_file.path),
        None => Err(anyhow!("{path} was renamed from {renamed_file_id:?}, which has no CommittedFile")),
    }
}

/// Deletes a file or a symbolic link, or a folder and everything in it.
fn remove_path(absolute_path: &Path) -> Result<(), std::io::Error> {
    match std::fs::symlink_metadata(absolute_path)?.is_dir() {
        true => std::fs::remove_dir_all(absolute_path),
        false => std::fs::remove_file(absolute_path),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        db::{blob::Blob, file::FileEntry},
        paths::{db_path, workspace_absolute_path, workspace_db_path},
        testing::{repo::TEST_BLOB_SIZE, rp},
        workspace::{activemerge::ActiveMerge, op::pending::refresh_pending},
    };

    fn first_tree() -> Tree {
        Tree::new()
            .file("a/b.txt", "b")
            .file("a/c.txt", "c")
            .file("d/e/f.txt", "f")
            .file("g.txt", "g")
            .dir("empty")
    }

    /// Bytes that `fastcdc` finds chunk boundaries in, unlike a run of one byte.
    fn varied_bytes(len: u32) -> Vec<u8> {
        (0..len).map(|i| (i.wrapping_mul(2_654_435_761) >> 13) as u8).collect()
    }

    async fn add_pending_file(ws: &TestWorkspace, path: &str, pending_file_type: PendingFileType, is_dir: bool, to_be_committed: bool) -> Result<(), anyhow::Error> {
        toasty::create!(PendingFile {
            path: rp(path),
            pending_file_type,
            is_dir,
            to_be_committed,
            workspace_id: WorkspaceId::ONLY,
        }).exec(&mut open_workspace_db(&ws.dir).await?).await?;
        Ok(())
    }

    #[tokio::test]
    async fn a_new_workspace_is_on_main_and_holds_nothing() -> Result<(), anyhow::Error> {
        let mut ws = TestWorkspace::new().await?;

        for path in [db_path(&ws.dir), workspace_db_path(&ws.dir)] {
            assert!(path.is_file(), "{} isn't there", path.display());
        }
        assert!(blobs_dir(&ws.dir).is_dir());

        let workspace = ws.workspace().await?;
        assert_eq!(workspace.working_parent, Parent::Branch(ws.repo.main));
        assert_eq!((workspace.name.as_str(), workspace.user_id), ("Workspace", ws.repo.user_id));
        assert_eq!(workspace.server_url, ServerUrl::try_new(TEST_SERVER_URL)?);
        assert_eq!(*workspace.active_merge, None);
        assert_eq!(ws.working_commit().await?, None);

        assert_eq!(ws.disk_tree()?, Tree::new());
        assert!(ws.pending().await?.is_empty());

        refresh_pending(&ws.dir).await?;
        assert!(ws.pending().await?.is_empty());
        Ok(())
    }

    #[tokio::test]
    async fn set_server_url_changes_only_the_server() -> Result<(), anyhow::Error> {
        let ws = TestWorkspace::with_tree(&Tree::new().file("a.txt", "a")).await?;
        let before = ws.workspace().await?;
        let server_url = ServerUrl::try_new("127.0.0.1:2")?;

        ws.set_server_url(server_url.clone()).await?;

        assert_eq!(ws.workspace().await?, Workspace { server_url, ..before });
        assert_eq!(crate::workspace_server_url(&ws.dir).await?, ServerUrl::try_new("127.0.0.1:2")?);
        Ok(())
    }

    #[tokio::test]
    async fn paths_are_the_ones_the_operations_use() -> Result<(), anyhow::Error> {
        let ws = TestWorkspace::new().await?;
        assert!(!ws.dir.to_string_lossy().contains('\\'));
        assert_eq!(ws.path("a/b.txt"), workspace_absolute_path(&ws.dir, &rp("a/b.txt")));
        assert_eq!(ws.path("a/b.txt"), ws.dir.join("a").join("b.txt"));
        Ok(())
    }

    // The fixture's end-to-end check.
    #[tokio::test]
    async fn a_workspace_built_from_a_commit_has_its_files_and_no_pending_changes() -> Result<(), anyhow::Error> {
        let tree = first_tree().file("big.bin", varied_bytes(5_000)).file("empty.txt", "").dir("d/empty-inner");
        let mut ws = TestWorkspace::with_tree(&tree).await?;
        let commit_id = ws.repo.latest_commit(ws.repo.main).await?;
        assert!(commit_id.is_some());
        assert_eq!(ws.workspace().await?.working_parent, Parent::Commit(commit_id.unwrap()));
        assert_eq!(ws.working_commit().await?, commit_id);
        assert_eq!(ws.disk_tree()?, tree);

        refresh_pending(&ws.dir).await?;
        assert!(ws.pending().await?.is_empty(), "{:?}", ws.pending().await?);
        assert_eq!(ws.disk_tree()?, tree);
        Ok(())
    }

    #[tokio::test]
    async fn the_commit_s_blobs_are_in_the_workspace_for_the_operations_to_read() -> Result<(), anyhow::Error> {
        let mut ws = TestWorkspace::with_tree(&Tree::new().file("big.bin", varied_bytes(5_000))).await?;
        let commit_id = ws.working_commit().await?.ok_or_else(|| anyhow!("No working commit"))?;
        let file_id = ws.repo.file_ids(commit_id).await?["big.bin"];
        let entry = crate::db::committedfile::CommittedFile::get_by_file_id(&mut ws.repo.db, file_id).await?.entry.0;
        let FileEntry::File(blob_ids) = entry else { bail!("big.bin isn't a file") };
        assert!(blob_ids.len() > 1, "split into {} blobs of at most {} bytes", blob_ids.len(), TEST_BLOB_SIZE.max);
        for blob_id in blob_ids {
            assert!(Blob::read(&blob_id, &blobs_dir(&ws.dir)).is_some(), "Blob {blob_id} isn't in .pvcs/blobs");
        }
        Ok(())
    }

    // The fixture's commits are older than any file a test writes (see CLOCK_START), so refresh_pending compares
    // the contents of every file
    #[tokio::test]
    async fn refresh_pending_sees_edits_made_right_after_the_commit() -> Result<(), anyhow::Error> {
        let ws = TestWorkspace::with_tree(&first_tree()).await?;
        ws.write("a/b.txt", "changed")?;
        ws.write("h.txt", "new")?;
        ws.remove("g.txt")?;

        refresh_pending(&ws.dir).await?;
        assert_eq!(ws.pending().await?, ["a/b.txt: Changed", "g.txt: Delete", "h.txt: Add"]);
        Ok(())
    }

    #[tokio::test]
    async fn pending_describes_each_kind_of_pending_file() -> Result<(), anyhow::Error> {
        let mut ws = TestWorkspace::with_tree(&first_tree()).await?;
        let commit_id = ws.working_commit().await?.ok_or_else(|| anyhow!("No working commit"))?;
        let file_ids = ws.repo.file_ids(commit_id).await?;

        add_pending_file(&ws, "new.txt", PendingFileType::Add, false, true).await?;
        add_pending_file(&ws, "new-dir", PendingFileType::Add, true, true).await?;
        add_pending_file(&ws, "a/b.txt", PendingFileType::Changed { changed_file_id: file_ids["a/b.txt"] }, false, false).await?;
        add_pending_file(&ws, "moved", PendingFileType::Renamed { renamed_file_id: file_ids["d"] }, true, true).await?;
        add_pending_file(&ws, "moved/e/renamed.txt", PendingFileType::Renamed { renamed_file_id: file_ids["d/e/f.txt"] }, false, true).await?;
        add_pending_file(&ws, "g2.txt", PendingFileType::RenamedAndChanged { renamed_and_changed_file_id: file_ids["g.txt"] }, false, false).await?;
        add_pending_file(&ws, "empty", PendingFileType::Delete { delete_file_id: file_ids["empty"] }, true, true).await?;
        add_pending_file(&ws, "a/c.txt", PendingFileType::Delete { delete_file_id: file_ids["a/c.txt"] }, false, true).await?;

        assert_eq!(ws.pending().await?, [
            "a/b.txt: Changed (not to be committed)",
            "a/c.txt: Delete",
            "empty/: Delete",
            "g2.txt: RenamedAndChanged from g.txt (not to be committed)",
            "moved/: Renamed from d/",
            "moved/e/renamed.txt: Renamed from d/e/f.txt",
            "new-dir/: Add",
            "new.txt: Add",
        ]);

        let paths = ws.pending_files().await?.into_iter().map(|pending_file| pending_file.path).collect::<Vec<_>>();
        assert_eq!(paths, ["a/b.txt", "a/c.txt", "empty", "g2.txt", "moved", "moved/e/renamed.txt", "new-dir", "new.txt"]);
        Ok(())
    }

    #[tokio::test]
    async fn pending_fails_on_a_rename_from_a_file_id_with_no_path() -> Result<(), anyhow::Error> {
        let ws = TestWorkspace::new().await?;
        add_pending_file(&ws, "x.txt", PendingFileType::Renamed { renamed_file_id: FileId::default() }, false, true).await?;
        let err = ws.pending().await.err().ok_or_else(|| anyhow!("pending() didn't fail"))?;
        assert!(err.to_string().starts_with("x.txt was renamed from"), "{err}");
        Ok(())
    }

    #[tokio::test]
    async fn an_in_memory_workspace_db_has_a_workspace_on_main_and_nothing_pending() -> Result<(), anyhow::Error> {
        let repo = TestRepo::new().await?;
        let mut workspace_db = in_memory_workspace_db(&repo).await?;
        let workspace = get_workspace(&mut workspace_db).await?;
        assert_eq!(workspace.working_parent, Parent::Branch(repo.main));
        assert_eq!((workspace.name.as_str(), workspace.user_id), ("Workspace", repo.user_id));
        assert_eq!(*workspace.active_merge, None);
        assert!(PendingFile::all().exec(&mut workspace_db).await?.is_empty());

        // Clones share it; another call makes a separate one
        toasty::create!(PendingFile {
            path: rp("a.txt"),
            pending_file_type: PendingFileType::Add,
            is_dir: false,
            to_be_committed: true,
            workspace_id: WorkspaceId::ONLY,
        }).exec(&mut workspace_db.clone()).await?;
        assert_eq!(PendingFile::all().exec(&mut workspace_db).await?.len(), 1);
        assert!(PendingFile::all().exec(&mut in_memory_workspace_db(&repo).await?).await?.is_empty());
        Ok(())
    }

    #[tokio::test]
    async fn reset_to_rewrites_the_disk_and_clears_pending_changes_and_merges() -> Result<(), anyhow::Error> {
        let tree1 = first_tree();
        let tree2 = first_tree().file("a/b.txt", "changed").without("d").file("h/i.txt", "i");
        let mut ws = TestWorkspace::with_tree(&tree1).await?;
        let main = ws.repo.main;
        let c1 = ws.repo.latest_commit(main).await?.ok_or_else(|| anyhow!("No commit"))?;
        let c2 = ws.repo.commit(main, &tree2).await?;
        let from_c1 = ws.repo.branch("from-c1", Parent::Commit(c1)).await?;
        let from_nothing = ws.repo.branch("from-nothing", Parent::Branch(main)).await?;

        // Untracked and ignored files, pending changes and a merge, all to be cleared away
        ws.write(".pvcsignore", "*.log")?;
        ws.write("a/debug.log", "log")?;
        ws.write("untracked/x.txt", "x")?;
        refresh_pending(&ws.dir).await?;
        assert!(!ws.pending().await?.is_empty());
        Workspace::update_by_workspace_id(WorkspaceId::ONLY)
            .active_merge(toasty::Json(Some(ActiveMerge::MergeReady { from_commit_id: c2, merged_files: toasty::Json(vec![]) })))
            .exec(&mut open_workspace_db(&ws.dir).await?).await?;

        ws.reset_to(Parent::Commit(c2)).await?;
        assert_eq!(ws.disk_tree()?, tree2);
        assert!(ws.pending().await?.is_empty());
        let workspace = ws.workspace().await?;
        assert_eq!((workspace.working_parent, &*workspace.active_merge), (Parent::Commit(c2), &None));
        refresh_pending(&ws.dir).await?;
        assert!(ws.pending().await?.is_empty());

        // A branch works from the commit it was made from, or from nothing
        ws.reset_to(Parent::Branch(from_c1)).await?;
        assert_eq!(ws.working_commit().await?, Some(c1));
        assert_eq!(ws.disk_tree()?, tree1);
        ws.reset_to(Parent::Branch(from_nothing)).await?;
        assert_eq!(ws.working_commit().await?, None);
        assert_eq!(ws.disk_tree()?, Tree::new());

        // The workspace's own folder is untouched
        assert!(db_path(&ws.dir).is_file());
        assert_eq!(ws.repo.tree(c2).await?, tree2);
        Ok(())
    }

    #[tokio::test]
    async fn the_file_helpers_change_only_the_disk() -> Result<(), anyhow::Error> {
        let ws = TestWorkspace::with_tree(&first_tree()).await?;
        ws.write("new/deep/x.txt", "x")?;
        ws.write("g.txt", "changed")?;
        ws.mkdir("made/inner")?;
        ws.rename("a", "renamed")?;
        ws.rename("renamed/b.txt", "renamed/b2.txt")?;
        ws.remove("d")?;
        ws.remove("renamed/c.txt")?;

        assert_eq!(ws.disk_tree()?, Tree::new()
            .file("g.txt", "changed")
            .file("new/deep/x.txt", "x")
            .dir("made/inner")
            .file("renamed/b2.txt", "b")
            .dir("empty"));
        assert!(ws.pending().await?.is_empty());
        Ok(())
    }

    #[tokio::test]
    async fn rename_needs_the_folder_it_moves_to() -> Result<(), anyhow::Error> {
        let ws = TestWorkspace::with_tree(&first_tree()).await?;
        let err = ws.rename("g.txt", "missing/g.txt").err().ok_or_else(|| anyhow!("rename didn't fail"))?;
        assert_eq!(err.to_string(), "Couldn't rename g.txt to missing/g.txt");
        Ok(())
    }

    #[tokio::test]
    async fn disk_tree_leaves_out_only_the_workspace_s_own_pvcs_folder() -> Result<(), anyhow::Error> {
        let ws = TestWorkspace::new().await?;
        ws.mkdir("sub/.pvcs")?;
        ws.write(".pvcs-not/x", "x")?;
        assert_eq!(ws.disk_tree()?, Tree::new().dir("sub/.pvcs").file(".pvcs-not/x", "x"));
        Ok(())
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn disk_tree_refuses_a_symbolic_link() -> Result<(), anyhow::Error> {
        let ws = TestWorkspace::with_tree(&first_tree()).await?;
        std::os::unix::fs::symlink(ws.path("a"), ws.path("link"))?;
        let err = ws.disk_tree().err().ok_or_else(|| anyhow!("disk_tree didn't fail"))?;
        assert_eq!(err.to_string(), "link is a symbolic link, which disk_tree doesn't read");

        // remove deletes the link, not what it points to
        ws.remove("link")?;
        assert_eq!(ws.disk_tree()?, first_tree());
        Ok(())
    }

    #[tokio::test]
    async fn merging_starts_a_merge_of_the_incoming_commit_with_nothing_merged() -> Result<(), anyhow::Error> {
        let ancestor = first_tree();
        let workspace = first_tree().file("g.txt", "workspace").file("w.txt", "w");
        let incoming = first_tree().file("g.txt", "incoming").file("n.txt", "n");
        let (mut ws, from) = TestWorkspace::merging(&ancestor, &workspace, &incoming).await?;
        assert_eq!(ws.disk_tree()?, workspace);
        assert!(ws.pending().await?.is_empty());
        assert_eq!(ws.repo.tree(from).await?, incoming);

        let to = ws.working_commit().await?.ok_or_else(|| anyhow!("No commit"))?;
        assert_eq!(ws.repo.tree(to).await?, workspace);
        let (conflicts, clean_files) = merge(&mut ws.repo.db, &to, &from).await?;
        assert_eq!((conflicts.len(), clean_files.len()), (1, 1));
        let expected = ActiveMerge::ResolvingMerge {
            from_commit_id: from,
            conflicts: toasty::Json(conflicts),
            clean_files: toasty::Json(clean_files),
            merged_files: toasty::Json(vec![]),
        };
        assert_eq!(ws.active_merge().await?, Some(expected));
        assert!(ws.merged().await?.is_empty());
        Ok(())
    }

    #[tokio::test]
    async fn merged_describes_each_merged_file_in_path_order() -> Result<(), anyhow::Error> {
        let ws = TestWorkspace::with_tree(&first_tree()).await?;
        assert!(ws.merged().await?.is_empty());
        let merged_file = |path: &str, merged_file_type, resolution| crate::workspace::mergedfile::MergedFile {
            path: rp(path), merged_file_type, resolution, pre_merge: None,
        };
        let file_id = FileId::default();
        let entry = crate::db::file::FileEntry::File(vec![]);
        let merged_files = vec![
            merged_file("g.txt", MergedFileType::Changed { changed_file_id: file_id, entry: entry.clone() }, Some(crate::db::op::merge::ConflictResolution::KeepIncoming)),
            merged_file("a", MergedFileType::Delete { delete_file_id: file_id, is_dir: true }, None),
            merged_file("n.txt", MergedFileType::Add { added_file_id: file_id, entry }, None),
        ];
        Workspace::update_by_workspace_id(WorkspaceId::ONLY)
            .active_merge(toasty::Json(Some(ActiveMerge::MergeReady { from_commit_id: CommitId::new(0), merged_files: toasty::Json(merged_files) })))
            .exec(&mut open_workspace_db(&ws.dir).await?).await?;
        assert_eq!(ws.merged().await?, ["a/: Delete", "g.txt: Changed (KeepIncoming)", "n.txt: Add"]);
        Ok(())
    }

    #[tokio::test]
    async fn start_merge_needs_a_commit_to_merge_into() -> Result<(), anyhow::Error> {
        let mut ws = TestWorkspace::with_tree(&first_tree()).await?;
        let commit = ws.working_commit().await?.ok_or_else(|| anyhow!("No commit"))?;
        let main = ws.repo.main;
        ws.reset_to(Parent::Branch(main)).await?;
        let err = ws.start_merge(commit).await.err().ok_or_else(|| anyhow!("start_merge didn't fail"))?;
        assert_eq!(err.to_string(), "A merge needs the workspace to work from a commit, not a branch");
        assert_eq!(ws.active_merge().await?, None);
        Ok(())
    }
}
