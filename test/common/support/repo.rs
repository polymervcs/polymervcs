//! `TestRepo`, a repository database for tests, and `Tree`, the contents of a commit.
//!
//! `TestRepo` writes rows the way the server does, so code that reads a repository sees what it would see in a real
//! one: the `Repository` row, a root `main` branch, and commits whose unchanged files and folders keep their `FileId`
//! from the parent commit (`find_changes`, `find_diffs` and `merge` depend on that). It skips the server's checks, so a
//! test can build states the server would refuse; tests that need a refusal call the blocker functions themselves.
//!
//! What it doesn't write: `CommitChange` rows (the server derives them with `find_changes`) and locks from commits.

use std::{
    collections::{BTreeMap, HashMap, HashSet},
    path::{Path, PathBuf},
};

use anyhow::{anyhow, ensure};
use fastcdc::v2020::StreamCDC;
use toasty_driver_turso::Turso;

use crate::{
    db::{
        blob::{Blob, BlobId},
        blobsize::BlobSize,
        branch::{Branch, BranchId, DeletedBranch},
        commit::{Commit, CommitId, DeletedCommit},
        commitchange::CommitChange,
        committedfile::CommittedFile,
        file::{FileEntry, FileId},
        lock::{Lock, LockId, LockType},
        lockrule::{LockRule, LockRuleId},
        manytomany::{ancestry::Ancestry, lockruledestinations::LockRuleDestinations},
        onetomany::{branchcommits::BranchCommits, branchparents::{BranchParents, Parent}},
        repository::{Repository, RepositoryId},
        user::UserId,
        workspaceid::WorkspaceId,
    },
    db_models,
    migrations::{DB_MIGRATIONS, migrate},
    paths::{RepoPath, blobs_dir, db_dir, db_path},
};

/// The ID of the fixtures' workspaces, which each have a database of their own.
pub const TEST_WORKSPACE_ID: WorkspaceId = WorkspaceId(uuid::Uuid::from_u128(0x7e57));

/// The repository's blob size: the smallest `fastcdc` allows, so a file of a few KB is split into several blobs.
pub const TEST_BLOB_SIZE: BlobSize = BlobSize { min: 64, average: 256, max: 1024 };

/// How far before now the fixture's clock starts. `refresh_pending` only compares a file's contents with its commit
/// when the file was modified after the commit was created or the workspace's files last matched it, whichever is
/// earlier. Starting an hour back (`TestWorkspace` sets the workspace's time the same way) makes every file a test
/// writes newer than every commit the fixture makes, so contents are always compared, however the test orders its writes and
/// commits and however coarse the file system's times are (a second on HFS+, two on FAT). A test of the
/// modification-time shortcut itself sets the file's time.
pub const CLOCK_START: jiff::SignedDuration = jiff::SignedDuration::from_hours(1);

/// What's at a path of a [`Tree`].
#[derive(Clone, PartialEq, Eq)]
pub enum TreeEntry {
    Dir,
    File(Vec<u8>),
}

impl std::fmt::Debug for TreeEntry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            TreeEntry::Dir => f.write_str("Dir"),
            TreeEntry::File(contents) => match std::str::from_utf8(contents) {
                Ok(text) => write!(f, "File({text:?})"),
                Err(_) => write!(f, "File({contents:?})"),
            },
        }
    }
}

/// The whole contents of a commit, by path: `a/b.txt`, with `/` and no leading or trailing `/`. Every folder is
/// listed, including the ones that only hold other entries, so two trees compare equal exactly when a workspace built
/// from them would be the same.
///
/// ```
/// use common::testing::Tree;
///
/// let tree = Tree::new().file("a/b.txt", "content").dir("empty");
/// // "a" is there too, as the folder holding "a/b.txt"
/// assert_eq!(tree.paths().collect::<Vec<_>>(), ["a", "a/b.txt", "empty"]);
///
/// let changed = tree.clone().file("a/b.txt", "changed").without("empty");
/// assert_eq!(changed.paths().collect::<Vec<_>>(), ["a", "a/b.txt"]);
/// ```
#[derive(Clone, Default, PartialEq, Eq)]
pub struct Tree(BTreeMap<String, TreeEntry>);

impl Tree {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds or replaces the file at `path`, and adds the folders it's in.
    ///
    /// Panics if `path` isn't a valid path, is a folder, or is under a file.
    #[must_use]
    pub fn file(mut self, path: &str, contents: impl AsRef<[u8]>) -> Self {
        self.add_parents(path);
        if let Some(TreeEntry::Dir) = self.0.get(path) {
            panic!("{path} is a folder, so it can't be made a file");
        }
        self.0.insert(path.to_string(), TreeEntry::File(contents.as_ref().to_vec()));
        self
    }

    /// Adds the folder at `path`, and the folders it's in. Only needed for a folder that holds nothing.
    ///
    /// Panics if `path` isn't a valid path, is a file, or is under a file.
    #[must_use]
    pub fn dir(mut self, path: &str) -> Self {
        self.add_parents(path);
        if let Some(TreeEntry::File(_)) = self.0.get(path) {
            panic!("{path} is a file, so it can't be made a folder");
        }
        self.0.insert(path.to_string(), TreeEntry::Dir);
        self
    }

    /// Removes `path` and, if it's a folder, everything under it.
    ///
    /// Panics if there's nothing at `path`.
    #[must_use]
    pub fn without(mut self, path: &str) -> Self {
        assert!(self.0.remove(path).is_some(), "There's nothing at {path} to remove");
        let under = format!("{path}/");
        self.0.retain(|other_path, _| !other_path.starts_with(&under));
        self
    }

    #[must_use]
    pub fn get(&self, path: &str) -> Option<&TreeEntry> {
        self.0.get(path)
    }

    #[must_use]
    pub fn entries(&self) -> &BTreeMap<String, TreeEntry> {
        &self.0
    }

    pub fn paths(&self) -> impl Iterator<Item = &str> {
        self.0.keys().map(String::as_str)
    }

    fn add_parents(&mut self, path: &str) {
        check_path(path);
        for parent_path in parent_paths(path) {
            match self.0.get(parent_path) {
                Some(TreeEntry::File(_)) => panic!("{parent_path} is a file, so it can't hold {path}"),
                Some(TreeEntry::Dir) => {},
                None => { self.0.insert(parent_path.to_string(), TreeEntry::Dir); },
            }
        }
    }
}

impl std::fmt::Debug for Tree {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_map().entries(&self.0).finish()
    }
}

/// A repository database, seeded the way the server seeds a new one.
pub struct TestRepo {
    pub db: toasty::Db,
    /// The root branch, which has no parent.
    pub main: BranchId,
    /// Who makes the commits, branches and locks the helpers create. Change it between calls to act as someone else.
    pub user_id: UserId,
    /// The workspace that holds the locks the helpers create.
    pub workspace_id: WorkspaceId,
    /// The contents of every blob the helpers have written, so trees can be read back without a blobs folder.
    blobs: HashMap<BlobId, Vec<u8>>,
    /// Where blobs are also written as files, for a repository in a workspace.
    blobs_dir: Option<PathBuf>,
    /// The time the next row is created at. Every helper moves it on by a millisecond, so IDs made from it (UUIDv7)
    /// sort in the order they were created, as the order of lock rules needs. It starts an hour in the past (see
    /// [`CLOCK_START`]).
    clock: jiff::Timestamp,
}

impl TestRepo {
    /// An in-memory repository. Clones of its `db` share it; another `TestRepo` is a separate database.
    pub async fn new() -> Result<Self, anyhow::Error> {
        Self::open(Turso::in_memory(), None).await
    }

    /// A repository stored in a workspace's `.pvcs/db/pvcs.db`, which `open_db(workspace_dir)` opens, with its blobs in
    /// the workspace's `.pvcs/blobs`. Creates the folders. The caller owns `workspace_dir` and deletes it.
    pub async fn in_workspace(workspace_dir: &Path) -> Result<Self, anyhow::Error> {
        let workspace_dir = workspace_dir.to_path_buf();
        std::fs::create_dir_all(db_dir(&workspace_dir))?;
        Self::open(Turso::file(db_path(&workspace_dir)), Some(blobs_dir(&workspace_dir))).await
    }

    async fn open(driver: Turso, blobs_dir: Option<PathBuf>) -> Result<Self, anyhow::Error> {
        let db = toasty::Db::builder().models(db_models()).build(driver).await?;
        migrate(&db, &DB_MIGRATIONS).await?;

        let mut repo = TestRepo {
            db,
            main: BranchId::default(),
            user_id: UserId::default(),
            workspace_id: TEST_WORKSPACE_ID,
            blobs: HashMap::new(),
            blobs_dir,
            clock: jiff::Timestamp::now() - CLOCK_START,
        };

        // As `open_server_db` seeds a new server database
        toasty::create!(Repository {
            repository_id: RepositoryId::ONLY,
            name: "Repository",
            commit_count: 0,
            blob_size: TEST_BLOB_SIZE,
            revision: 1,
            pruned_revision: 0,
        }).exec(&mut repo.db).await?;

        let creation_time = repo.tick();
        repo.main = BranchId::new(&creation_time);
        toasty::create!(Branch {
            branch_id: repo.main,
            name: "main",
            creation_time,
            user_id: repo.user_id,
            revision: 1,
        }).exec(&mut repo.db).await?;

        Ok(repo)
    }

    /// Commits `tree` as the whole contents of a new commit on `branch`, after its latest commit, or as its first.
    pub async fn commit(&mut self, branch: BranchId, tree: &Tree) -> Result<CommitId, anyhow::Error> {
        let parent = self.working_parent(branch).await?;
        self.create_commit(parent, None, tree).await
    }

    /// Commits `tree` from `parent`, as a workspace working from it would. Doesn't check that `parent` is its branch's
    /// latest commit, as the server does.
    pub async fn commit_from(&mut self, parent: Parent, tree: &Tree) -> Result<CommitId, anyhow::Error> {
        self.create_commit(parent, None, tree).await
    }

    /// Like [`commit`](Self::commit), for a merge of `merge_from` into `branch` whose result is `tree`.
    pub async fn merge_commit(&mut self, branch: BranchId, merge_from: CommitId, tree: &Tree) -> Result<CommitId, anyhow::Error> {
        let parent = self.working_parent(branch).await?;
        self.create_commit(parent, Some(merge_from), tree).await
    }

    /// Creates a branch named `name` from `parent`: a branch (from before it had commits, or after them) or a commit.
    pub async fn branch(&mut self, name: &str, parent: Parent) -> Result<BranchId, anyhow::Error> {
        let revision = self.bump_revision().await?.revision;
        let creation_time = self.tick();
        let branch_id = BranchId::new(&creation_time);

        toasty::create!(Branch {
            branch_id,
            name,
            creation_time,
            user_id: self.user_id,
            revision,
        }).exec(&mut self.db).await?;

        toasty::create!(BranchParents {
            branch_id,
            creation_time,
            parent,
            revision,
        }).exec(&mut self.db).await?;

        Ok(branch_id)
    }

    /// Deletes a commit as the server does, leaving a `DeletedCommit`. Doesn't check `get_delete_blocker`.
    pub async fn delete_commit(&mut self, commit_id: CommitId) -> Result<(), anyhow::Error> {
        let revision = self.bump_revision().await?.revision;
        let time = self.tick();

        BranchCommits::filter_by_commit_id(commit_id).delete().exec(&mut self.db).await?;
        CommitChange::filter_by_commit_id(commit_id).delete().exec(&mut self.db).await?;
        Commit::filter_by_commit_id(commit_id).delete().exec(&mut self.db).await?;
        toasty::create!(DeletedCommit { commit_id, time, revision }).exec(&mut self.db).await?;

        Ok(())
    }

    /// Deletes a branch as the server does, leaving a `DeletedBranch`. Doesn't check `get_delete_blocker`, and leaves
    /// any commits on it in place.
    pub async fn delete_branch(&mut self, branch_id: BranchId) -> Result<(), anyhow::Error> {
        let revision = self.bump_revision().await?.revision;
        let time = self.tick();

        BranchParents::filter_by_branch_id(branch_id).delete().exec(&mut self.db).await?;
        Branch::filter_by_branch_id(branch_id).delete().exec(&mut self.db).await?;
        toasty::create!(DeletedBranch { branch_id, time, revision }).exec(&mut self.db).await?;

        Ok(())
    }

    /// Locks `file_path` toward `destination` for a workspace on `holder`, as locking files before a commit does.
    pub async fn lock(&mut self, file_path: &str, destination: BranchId, holder: BranchId) -> Result<LockId, anyhow::Error> {
        self.create_lock(file_path, destination, holder, None, LockType::Locked).await
    }

    /// A lock on `file_path` toward `destination` retained by `holder_commit`, as committing a change to a locked file on
    /// another branch than the destination leaves.
    pub async fn retained_lock(&mut self, file_path: &str, destination: BranchId, holder_commit: CommitId) -> Result<LockId, anyhow::Error> {
        let holder = self.branch_of(&Parent::Commit(holder_commit)).await?;
        self.create_lock(file_path, destination, holder, Some(holder_commit), LockType::Retained).await
    }

    /// Adds a lock rule after the existing ones (later rules win). Doesn't validate `pattern` or `excluded_branches`.
    pub async fn lock_rule(&mut self, pattern: &str, destinations: &[BranchId], excluded_branches: &[&str]) -> Result<LockRuleId, anyhow::Error> {
        self.bump_revision().await?;
        let lock_rule_id = LockRuleId::new(&self.tick());

        toasty::create!(LockRule {
            lock_rule_id: lock_rule_id,
            excluded_branches: excluded_branches.iter().map(|branch| branch.to_string()).collect::<Vec<_>>(),
            pattern,
        }).exec(&mut self.db).await?;

        for branch_id in destinations {
            toasty::create!(LockRuleDestinations {
                lock_rule_id: lock_rule_id,
                branch_id: *branch_id,
            }).exec(&mut self.db).await?;
        }

        Ok(lock_rule_id)
    }

    /// The branch's latest commit. Commit IDs only grow, so it's the highest one on the branch.
    pub async fn latest_commit(&mut self, branch: BranchId) -> Result<Option<CommitId>, anyhow::Error> {
        Ok(BranchCommits::filter_by_branch_id(branch).exec(&mut self.db).await?
            .into_iter()
            .map(|branch_commit| branch_commit.commit_id)
            .max())
    }

    /// Where a workspace on `branch` works from: its latest commit, or the branch itself if it has none.
    pub async fn working_parent(&mut self, branch: BranchId) -> Result<Parent, anyhow::Error> {
        Ok(match self.latest_commit(branch).await? {
            Some(commit_id) => Parent::Commit(commit_id),
            None => Parent::Branch(branch),
        })
    }

    pub async fn root_file_id(&mut self, commit_id: CommitId) -> Result<FileId, anyhow::Error> {
        let Some(commit) = Commit::filter_by_commit_id(commit_id).first().exec(&mut self.db).await? else {
            return Err(anyhow!("Commit {commit_id} doesn't exist"));
        };
        Ok(commit.root_file_id)
    }

    /// Reads a commit's tree back, with each file's contents put together from its blobs.
    pub async fn tree(&mut self, commit_id: CommitId) -> Result<Tree, anyhow::Error> {
        let mut tree = BTreeMap::new();
        for (path, (_, entry)) in self.read_entries(commit_id).await? {
            let tree_entry = match entry {
                FileEntry::Directory => TreeEntry::Dir,
                FileEntry::File(blob_ids) => TreeEntry::File(self.read_contents(&blob_ids)?),
            };
            tree.insert(path, tree_entry);
        }
        Ok(Tree(tree))
    }

    /// The `FileId` at each path of a commit's tree, not including the root.
    pub async fn file_ids(&mut self, commit_id: CommitId) -> Result<BTreeMap<String, FileId>, anyhow::Error> {
        Ok(self.read_entries(commit_id).await?
            .into_iter()
            .map(|(path, (file_id, _))| (path, file_id))
            .collect())
    }

    /// Every blob the helpers have written, as a server's blob storage holds them: each blob of every file committed so
    /// far, once.
    #[must_use]
    pub fn blobs(&self) -> Vec<Blob> {
        self.blobs.iter().map(|(blob_id, bytes)| Blob { blob_id: *blob_id, bytes: bytes.clone() }).collect()
    }

    async fn create_commit(&mut self, parent: Parent, merge_from: Option<CommitId>, tree: &Tree) -> Result<CommitId, anyhow::Error> {
        let branch_id = self.branch_of(&parent).await?;
        let parent_commit_id = self.parent_commit_id(&parent).await?;
        let old_entries = match parent_commit_id {
            Some(parent_commit_id) => self.read_entries(parent_commit_id).await?,
            None => BTreeMap::new(),
        };

        let mut new_entries = BTreeMap::new();
        for (path, tree_entry) in tree.entries() {
            let entry = match tree_entry {
                TreeEntry::Dir => FileEntry::Directory,
                TreeEntry::File(contents) => FileEntry::File(self.write_blobs(contents)?),
            };
            new_entries.insert(path.as_str(), entry);
        }

        // As the client builds a commit: whatever was added, changed or deleted gets a new FileId, and so does every
        // folder it's in, up to the root. Everything else keeps the FileId it had in the parent commit.
        let mut changed_paths = new_entries.iter()
            .filter(|(path, entry)| old_entries.get(**path).map(|(_, old_entry)| old_entry) != Some(*entry))
            .map(|(path, _)| *path)
            .collect::<HashSet<_>>();
        changed_paths.extend(old_entries.keys().map(String::as_str).filter(|path| !new_entries.contains_key(path)));
        let mut changed_folders = HashSet::new();
        for path in &changed_paths {
            for parent_path in parent_paths(path) {
                if !changed_folders.insert(parent_path) { break; }
            }
        }

        let repository = self.bump_revision().await?;
        let revision = repository.revision;
        let commit_id = CommitId::new(repository.commit_count);
        let creation_time = self.tick();
        let root_file_id = FileId::new(&creation_time);

        toasty::create!(Commit {
            commit_id,
            root_file_id,
            message: format!("Commit {commit_id}"),
            creation_time,
            user_id: self.user_id,
            parent_commit_id,
            merge_from_commit_id: merge_from,
            revision,
        }).exec(&mut self.db).await?;

        toasty::create!(BranchCommits {
            branch_id,
            commit_id,
            creation_time,
            revision,
        }).exec(&mut self.db).await?;

        self.create_file_rows(FileId::ROOT_PARENT, root_file_id, "", FileEntry::Directory, creation_time, revision).await?;

        // Sorted by path, so each folder comes before what's in it
        let mut file_ids = HashMap::from([("", root_file_id)]);
        let mut kept_paths = HashSet::new();
        for (path, entry) in new_entries {
            let parent_path = parent_path(path);
            let parent_file_id = file_ids[parent_path];
            if !changed_paths.contains(path) && !changed_folders.contains(path) {
                let (file_id, _) = old_entries[path];
                file_ids.insert(path, file_id);
                kept_paths.insert(path);
                // Under a folder that has a new FileId, it needs an Ancestry row under that one too
                if !kept_paths.contains(parent_path) {
                    toasty::create!(Ancestry {
                        creation_time,
                        revision,
                        parent_file_id,
                        child_file_id: file_id,
                    }).exec(&mut self.db).await?;
                }
                continue;
            }

            let file_id = FileId::new(&creation_time);
            file_ids.insert(path, file_id);
            self.create_file_rows(parent_file_id, file_id, path, entry, creation_time, revision).await?;
        }

        Repository::update_by_repository_id(RepositoryId::ONLY)
            .commit_count(repository.commit_count + 1)
            .exec(&mut self.db).await?;

        Ok(commit_id)
    }

    async fn create_file_rows(&mut self, parent_file_id: FileId, file_id: FileId, path: &str, entry: FileEntry, creation_time: jiff::Timestamp, revision: u64) -> Result<(), anyhow::Error> {
        toasty::create!(Ancestry {
            creation_time,
            revision,
            parent_file_id,
            child_file_id: file_id,
        }).exec(&mut self.db).await?;

        toasty::create!(CommittedFile {
            file_id,
            creation_time,
            revision,
            path: RepoPath::from_slash(path),
            entry: toasty::Json(entry),
        }).exec(&mut self.db).await?;

        Ok(())
    }

    async fn create_lock(&mut self, file_path: &str, destination: BranchId, holder: BranchId, holder_commit: Option<CommitId>, lock_type: LockType) -> Result<LockId, anyhow::Error> {
        let revision = self.bump_revision().await?.revision;
        let creation_time = self.tick();
        let lock_id = LockId::new(&creation_time);

        toasty::create!(Lock {
            lock_id,
            file_path: RepoPath::from_slash(file_path),
            destination_branch_id: destination,
            holder_branch_id: holder,
            holder_commit_id: holder_commit,
            lock_type,
            user_id: self.user_id,
            workspace_id: self.workspace_id,
            creation_time,
            revision,
        }).exec(&mut self.db).await?;

        Ok(lock_id)
    }

    /// Every path of a commit's tree with its FileId and entry, checking that the rows hold together as a tree.
    async fn read_entries(&mut self, commit_id: CommitId) -> Result<BTreeMap<String, (FileId, FileEntry)>, anyhow::Error> {
        let root_file_id = self.root_file_id(commit_id).await?;
        let root_ancestry = Ancestry::filter_by_parent_file_id_and_child_file_id(FileId::ROOT_PARENT, root_file_id).first().exec(&mut self.db).await?;
        ensure!(root_ancestry.is_some(),"Commit {commit_id}'s root {root_file_id:?} has no Ancestry row");
        let (root_path, root_entry) = self.read_file(root_file_id).await?;
        ensure!(root_path.is_empty(), "Commit {commit_id}'s root has the path {root_path:?}");
        ensure!(root_entry.is_dir(), "Commit {commit_id}'s root isn't a folder");

        let mut entries = BTreeMap::new();
        let mut folders = vec![(root_file_id, String::new())];
        while let Some((folder_file_id, folder_path)) = folders.pop() {
            for ancestry in Ancestry::filter_by_parent_file_id(folder_file_id).exec(&mut self.db).await? {
                let file_id = ancestry.child_file_id;
                let (path, entry) = self.read_file(file_id).await?;
                ensure!(parent_path(&path) == folder_path, "{path} is listed in the folder {folder_path:?}");
                if entry.is_dir() {
                    folders.push((file_id, path.clone()));
                }
                if entries.insert(path.clone(), (file_id, entry)).is_some() {
                    return Err(anyhow!("{path} is in commit {commit_id} more than once"));
                }
            }
        }
        Ok(entries)
    }

    async fn read_file(&mut self, file_id: FileId) -> Result<(String, FileEntry), anyhow::Error> {
        let Some(committed_file) = CommittedFile::filter_by_file_id(file_id).first().exec(&mut self.db).await? else {
            return Err(anyhow!("{file_id:?} has no CommittedFile"));
        };
        Ok((committed_file.path.to_slash(), committed_file.entry.0))
    }

    /// Splits `contents` into blobs as a workspace splits a file, and keeps them.
    fn write_blobs(&mut self, contents: &[u8]) -> Result<Vec<BlobId>, anyhow::Error> {
        let BlobSize { min, average, max } = TEST_BLOB_SIZE;
        let mut blob_ids = vec![];
        for chunk in StreamCDC::new(contents, min as usize, average as usize, max as usize) {
            let data = chunk?.data;
            let blob = Blob { blob_id: BlobId::new(&data), bytes: data };
            if let Some(blobs_dir) = &self.blobs_dir {
                blob.write_if_new(blobs_dir)?;
            }
            blob_ids.push(blob.blob_id);
            self.blobs.insert(blob.blob_id, blob.bytes);
        }
        Ok(blob_ids)
    }

    fn read_contents(&self, blob_ids: &[BlobId]) -> Result<Vec<u8>, anyhow::Error> {
        let mut contents = vec![];
        for blob_id in blob_ids {
            match self.blobs.get(blob_id) {
                Some(bytes) => contents.extend_from_slice(bytes),
                None => {
                    let blob = self.blobs_dir.as_ref()
                        .and_then(|blobs_dir| Blob::read(blob_id, blobs_dir))
                        .ok_or_else(|| anyhow!("Blob {blob_id} not found"))?;
                    contents.extend_from_slice(&blob.bytes);
                },
            }
        }
        Ok(contents)
    }

    /// The branch a commit from `parent` goes on.
    async fn branch_of(&mut self, parent: &Parent) -> Result<BranchId, anyhow::Error> {
        match parent {
            Parent::Branch(branch_id) => Ok(*branch_id),
            Parent::Commit(commit_id) => match BranchCommits::filter_by_commit_id(commit_id).first().exec(&mut self.db).await? {
                Some(branch_commit) => Ok(branch_commit.branch_id),
                None => Err(anyhow!("Commit {commit_id} has no branch")),
            },
        }
    }

    /// The commit a commit from `parent` follows, whose tree a workspace working from `parent` has: `parent` itself, or
    /// for a branch the commit it (or the branch it was made from, and so on) was made from. `None` for a branch that
    /// starts from nothing.
    pub async fn parent_commit_id(&mut self, parent: &Parent) -> Result<Option<CommitId>, anyhow::Error> {
        let mut parent = parent.clone();
        loop {
            match parent {
                Parent::Commit(commit_id) => return Ok(Some(commit_id)),
                Parent::Branch(branch_id) => match BranchParents::filter_by_branch_id(branch_id).first().exec(&mut self.db).await? {
                    Some(branch_parent) => parent = branch_parent.parent,
                    None => return Ok(None),
                },
            }
        }
    }

    async fn bump_revision(&mut self) -> Result<Repository, anyhow::Error> {
        let repository = Repository::get_by_repository_id(&mut self.db, RepositoryId::ONLY).await?;
        let revision = repository.revision + 1;
        Repository::update_by_repository_id(RepositoryId::ONLY)
            .revision(revision)
            .exec(&mut self.db).await?;
        Ok(Repository { revision, ..repository })
    }

    fn tick(&mut self) -> jiff::Timestamp {
        let time = self.clock;
        self.clock = time + jiff::SignedDuration::from_millis(1);
        time
    }
}

/// The folder `path` is in, or `""` for the root.
fn parent_path(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(parent_path, _)| parent_path)
}

/// The folders `path` is in, innermost first, not including the root.
fn parent_paths(path: &str) -> impl Iterator<Item = &str> {
    path.rmatch_indices('/').map(|(i, _)| &path[..i])
}

fn check_path(path: &str) {
    assert!(!path.is_empty(), "A tree path can't be empty");
    assert!(!path.contains('\\'), "Tree paths use /, not \\: {path}");
    assert!(
        path.split('/').all(|name| !name.is_empty() && name != "." && name != ".."),
        "{path} has an empty, . or .. name, or starts or ends with /",
    );
}

#[cfg(test)]
mod tests {
    use rstest::rstest;

    use super::*;
    use crate::{db::diff::find_diffs, open_db, testing::sorted, workspace::op::pending::snapshot_entry};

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

    async fn commit_row(repo: &mut TestRepo, commit_id: CommitId) -> Result<Commit, anyhow::Error> {
        Commit::filter_by_commit_id(commit_id).first().exec(&mut repo.db).await?.ok_or_else(|| anyhow!("Commit {commit_id} not found"))
    }

    /// The paths whose FileId is the same in both commits
    async fn kept_paths(repo: &mut TestRepo, from: CommitId, to: CommitId) -> Result<Vec<String>, anyhow::Error> {
        let from_file_ids = repo.file_ids(from).await?;
        Ok(repo.file_ids(to).await?
            .into_iter()
            .filter(|(path, file_id)| from_file_ids.get(path) == Some(file_id))
            .map(|(path, _)| path)
            .collect())
    }

    #[test]
    fn a_tree_lists_the_folders_its_files_are_in() {
        let tree = Tree::new().file("a/b/c.txt", "c").dir("d/e");
        assert_eq!(tree.paths().collect::<Vec<_>>(), ["a", "a/b", "a/b/c.txt", "d", "d/e"]);
        assert_eq!(tree.get("a/b"), Some(&TreeEntry::Dir));
        assert_eq!(tree.get("a/b/c.txt"), Some(&TreeEntry::File(b"c".to_vec())));
    }

    #[test]
    fn a_file_can_be_replaced_and_a_folder_added_twice() {
        let tree = Tree::new().file("a/b.txt", "old").file("a/b.txt", "new").dir("a");
        assert_eq!(tree, Tree::new().file("a/b.txt", "new"));
    }

    #[test]
    fn without_removes_a_folder_and_what_is_under_it_but_not_names_that_start_the_same() {
        let tree = Tree::new().file("a/b.txt", "b").file("a2.txt", "a2").file("a-b/c.txt", "c").without("a");
        assert_eq!(tree.paths().collect::<Vec<_>>(), ["a-b", "a-b/c.txt", "a2.txt"]);
    }

    #[test]
    fn a_tree_shows_file_contents_as_text_when_it_is_text() {
        let tree = Tree::new().file("a.txt", "hello").file("b.bin", [0xff, 0x00]);
        assert_eq!(format!("{tree:?}"), r#"{"a.txt": File("hello"), "b.bin": File([255, 0])}"#);
    }

    #[rstest]
    #[case::empty("")]
    #[case::leading_slash("/a")]
    #[case::trailing_slash("a/")]
    #[case::empty_name("a//b")]
    #[case::backslash("a\\b")]
    #[case::dot("a/./b")]
    #[case::dot_dot("a/../b")]
    #[should_panic]
    fn a_tree_refuses_a_bad_path(#[case] path: &str) {
        let _tree = Tree::new().file(path, "x");
    }

    #[test]
    #[should_panic(expected = "a is a file, so it can't hold a/b.txt")]
    fn a_tree_refuses_a_file_under_a_file() {
        let _tree = Tree::new().file("a", "a").file("a/b.txt", "b");
    }

    #[test]
    #[should_panic(expected = "a is a folder, so it can't be made a file")]
    fn a_tree_refuses_to_make_a_folder_a_file() {
        let _tree = Tree::new().file("a/b.txt", "b").file("a", "a");
    }

    #[test]
    #[should_panic(expected = "a is a file, so it can't be made a folder")]
    fn a_tree_refuses_to_make_a_file_a_folder() {
        let _tree = Tree::new().file("a", "a").dir("a");
    }

    #[test]
    #[should_panic(expected = "There's nothing at a to remove")]
    fn without_refuses_a_path_that_is_not_there() {
        let _tree = Tree::new().without("a");
    }

    #[tokio::test]
    async fn a_new_repo_has_a_main_branch_and_no_commits() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;

        let repository = Repository::get_by_repository_id(&mut repo.db, RepositoryId::ONLY).await?;
        assert_eq!((repository.commit_count, repository.revision, repository.blob_size), (0, 1, TEST_BLOB_SIZE));
        let branches = Branch::all().exec(&mut repo.db).await?;
        assert_eq!(branches.iter().map(|branch| (branch.branch_id, branch.name.as_str())).collect::<Vec<_>>(), [(main, "main")]);
        assert!(BranchParents::filter_by_branch_id(main).first().exec(&mut repo.db).await?.is_none());
        assert!(Commit::all().exec(&mut repo.db).await?.is_empty());
        assert_eq!(repo.latest_commit(main).await?, None);
        assert_eq!(repo.working_parent(main).await?, Parent::Branch(main));
        Ok(())
    }

    // The fixture's end-to-end check.
    #[tokio::test]
    async fn main_with_two_commits_and_a_child_branch_reads_back_as_written() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        let tree1 = first_tree();
        let tree2 = tree1.clone().file("a/b.txt", "b changed").file("h/i.txt", "i").without("g.txt");
        let tree3 = tree2.clone().without("a").dir("empty/inner");

        let c1 = repo.commit(main, &tree1).await?;
        let c2 = repo.commit(main, &tree2).await?;
        let feature = repo.branch("feature", Parent::Commit(c2)).await?;
        let c3 = repo.commit(feature, &tree3).await?;

        assert_eq!(repo.tree(c1).await?, tree1);
        assert_eq!(repo.tree(c2).await?, tree2);
        assert_eq!(repo.tree(c3).await?, tree3);

        assert_eq!([c1, c2, c3], [CommitId(0), CommitId(1), CommitId(2)]);
        assert_eq!(commit_row(&mut repo, c1).await?.parent_commit_id, None);
        assert_eq!(commit_row(&mut repo, c2).await?.parent_commit_id, Some(c1));
        assert_eq!(commit_row(&mut repo, c3).await?.parent_commit_id, Some(c2));
        assert_eq!(repo.latest_commit(main).await?, Some(c2));
        assert_eq!(repo.latest_commit(feature).await?, Some(c3));
        assert_eq!(repo.working_parent(feature).await?, Parent::Commit(c3));
        let feature_parent = BranchParents::filter_by_branch_id(feature).first().exec(&mut repo.db).await?.map(|branch_parent| branch_parent.parent);
        assert_eq!(feature_parent, Some(Parent::Commit(c2)));

        let repository = Repository::get_by_repository_id(&mut repo.db, RepositoryId::ONLY).await?;
        assert_eq!(repository.commit_count, 3);
        Ok(())
    }

    #[tokio::test]
    async fn only_what_changed_and_the_folders_it_is_in_get_new_file_ids() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let c1 = repo.commit(repo.main, &first_tree()).await?;
        let c2 = repo.commit(repo.main, &first_tree().file("a/b.txt", "changed").without("d/e/f.txt")).await?;

        assert_eq!(kept_paths(&mut repo, c1, c2).await?, ["a/c.txt", "empty", "g.txt"]);
        assert_ne!(repo.root_file_id(c1).await?, repo.root_file_id(c2).await?);
        Ok(())
    }

    #[tokio::test]
    async fn an_unchanged_commit_keeps_every_file_id_but_the_root() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let c1 = repo.commit(repo.main, &first_tree()).await?;
        let c2 = repo.commit(repo.main, &first_tree()).await?;

        assert_eq!(kept_paths(&mut repo, c1, c2).await?, first_tree().paths().collect::<Vec<_>>());
        assert_ne!(repo.root_file_id(c1).await?, repo.root_file_id(c2).await?);
        Ok(())
    }

    #[tokio::test]
    async fn a_moved_folder_and_a_file_turned_folder_get_new_file_ids() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let c1 = repo.commit(repo.main, &Tree::new().file("x", "x").file("dir/sub/y.txt", "y").file("z.txt", "z")).await?;
        let c2 = repo.commit(repo.main, &Tree::new().file("x/inner.txt", "x").file("moved/sub/y.txt", "y").file("z.txt", "z")).await?;

        assert_eq!(kept_paths(&mut repo, c1, c2).await?, ["z.txt"]);
        Ok(())
    }

    #[tokio::test]
    async fn a_branch_s_first_commit_follows_the_commit_the_branch_was_made_from() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        let early = repo.branch("early", Parent::Branch(main)).await?;
        let c1 = repo.commit(main, &first_tree()).await?;
        let from_commit = repo.branch("from-commit", Parent::Commit(c1)).await?;
        let from_branch = repo.branch("from-branch", Parent::Branch(from_commit)).await?;

        // Made from main before it had commits, so it starts from nothing
        let e1 = repo.commit(early, &first_tree()).await?;
        assert_eq!(commit_row(&mut repo, e1).await?.parent_commit_id, None);
        assert!(kept_paths(&mut repo, c1, e1).await?.is_empty());

        // Made from a branch that was made from c1 and has no commits of its own
        let b1 = repo.commit(from_branch, &first_tree().file("g.txt", "changed")).await?;
        assert_eq!(commit_row(&mut repo, b1).await?.parent_commit_id, Some(c1));
        assert_eq!(kept_paths(&mut repo, c1, b1).await?, ["a", "a/b.txt", "a/c.txt", "d", "d/e", "d/e/f.txt", "empty"]);
        assert_eq!(repo.latest_commit(from_branch).await?, Some(b1));
        assert_eq!(repo.latest_commit(from_commit).await?, None);
        Ok(())
    }

    #[tokio::test]
    async fn commit_from_and_merge_commit_set_the_commit_s_parents() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        let c1 = repo.commit(main, &first_tree()).await?;
        let feature = repo.branch("feature", Parent::Commit(c1)).await?;
        let f1 = repo.commit(feature, &first_tree().file("g.txt", "feature")).await?;
        let merge = repo.merge_commit(main, f1, &first_tree().file("g.txt", "feature")).await?;
        // Not after main's latest, as the server would refuse
        let stale = repo.commit_from(Parent::Commit(c1), &first_tree()).await?;

        let merge_row = commit_row(&mut repo, merge).await?;
        assert_eq!((merge_row.parent_commit_id, merge_row.merge_from_commit_id), (Some(c1), Some(f1)));
        assert_eq!(commit_row(&mut repo, stale).await?.parent_commit_id, Some(c1));
        assert_eq!(repo.branch_of(&Parent::Commit(stale)).await?, main);
        Ok(())
    }

    #[tokio::test]
    async fn file_contents_are_split_into_blobs_as_a_workspace_splits_them() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let big = varied_bytes(20_000);
        let tree = Tree::new().file("big.bin", &big).file("empty.txt", "").file("small.txt", "small");
        let c1 = repo.commit(repo.main, &tree).await?;
        assert_eq!(repo.tree(c1).await?, tree);

        let entries = repo.read_entries(c1).await?;
        let FileEntry::File(big_blob_ids) = &entries["big.bin"].1 else { panic!("big.bin isn't a file") };
        assert!(big_blob_ids.len() >= 20, "{} blobs, but none can be over {} bytes", big_blob_ids.len(), TEST_BLOB_SIZE.max);
        assert_eq!(entries["empty.txt"].1, FileEntry::File(vec![]));
        assert_eq!(entries["small.txt"].1, FileEntry::File(vec![BlobId::new(b"small")]));

        // The same entries a workspace makes from the same files, so a workspace built from the commit has no changes
        let dir = tempfile::tempdir()?;
        let blobs_dir = dir.path().join("blobs");
        for (path, contents) in [("big.bin", big.as_slice()), ("empty.txt", b"".as_slice()), ("small.txt", b"small".as_slice())] {
            let file_path = dir.path().join(path);
            std::fs::write(&file_path, contents)?;
            assert_eq!(snapshot_entry(&file_path, &TEST_BLOB_SIZE, &blobs_dir)?, Some(entries[path].1.clone()), "{path}");
        }
        Ok(())
    }

    #[tokio::test]
    async fn blobs_gives_each_blob_of_every_commit_once() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        assert!(repo.blobs().is_empty());
        let big = varied_bytes(5_000);
        let c1 = repo.commit(repo.main, &Tree::new().file("big.bin", &big).file("a.txt", "a")).await?;
        // A copy, and a file another commit has, add no blobs
        let c2 = repo.commit(repo.main, &Tree::new().file("copy.bin", &big).file("a.txt", "a").file("b.txt", "b")).await?;

        let mut referenced = HashSet::new();
        for commit_id in [c1, c2] {
            for (_, entry) in repo.read_entries(commit_id).await?.into_values() {
                if let FileEntry::File(blob_ids) = entry {
                    referenced.extend(blob_ids);
                }
            }
        }
        let blobs = repo.blobs();
        assert_eq!(blobs.len(), referenced.len());
        assert_eq!(blobs.iter().map(|blob| blob.blob_id).collect::<HashSet<_>>(), referenced);
        for blob in blobs {
            assert_eq!(BlobId::new(&blob.bytes), blob.blob_id);
        }
        Ok(())
    }

    #[tokio::test]
    async fn every_write_bumps_the_revision_and_stamps_its_rows() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        let c1 = repo.commit(main, &first_tree()).await?;
        let feature = repo.branch("feature", Parent::Commit(c1)).await?;
        repo.lock_rule("*.txt", &[main], &[]).await?;
        let lock_id = repo.lock("g.txt", main, feature).await?;
        repo.delete_commit(c1).await?;

        let repository = Repository::get_by_repository_id(&mut repo.db, RepositoryId::ONLY).await?;
        assert_eq!(repository.revision, 6);
        let file_ids = repo.file_ids(c1).await.err();
        assert!(file_ids.is_some(), "c1 was deleted, so its tree can't be found from it");

        let mut revisions = Ancestry::all().exec(&mut repo.db).await?.into_iter().map(|row| row.revision).collect::<Vec<_>>();
        revisions.extend(CommittedFile::all().exec(&mut repo.db).await?.into_iter().map(|row| row.revision));
        assert_eq!(revisions.len(), 2 * 9, "the root and the 8 paths of first_tree");
        assert!(revisions.iter().all(|revision| *revision == 2));
        assert_eq!(Branch::get_by_branch_id(&mut repo.db, feature).await?.revision, 3);
        assert_eq!(Lock::get_by_lock_id(&mut repo.db, lock_id).await?.revision, 5);
        assert_eq!(DeletedCommit::get_by_commit_id(&mut repo.db, c1).await?.revision, 6);
        Ok(())
    }

    #[tokio::test]
    async fn deleting_a_commit_or_a_branch_leaves_a_tombstone() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        let c1 = repo.commit(main, &first_tree()).await?;
        let c2 = repo.commit(main, &first_tree().file("g.txt", "changed")).await?;

        repo.delete_commit(c2).await?;
        assert!(Commit::filter_by_commit_id(c2).first().exec(&mut repo.db).await?.is_none());
        assert!(BranchCommits::filter_by_commit_id(c2).first().exec(&mut repo.db).await?.is_none());
        assert!(DeletedCommit::filter_by_commit_id(c2).first().exec(&mut repo.db).await?.is_some());
        assert_eq!(repo.latest_commit(main).await?, Some(c1));

        // Commit IDs aren't reused
        let c3 = repo.commit(main, &first_tree()).await?;
        assert_eq!(c3, CommitId(2));
        assert_eq!(commit_row(&mut repo, c3).await?.parent_commit_id, Some(c1));

        let feature = repo.branch("feature", Parent::Commit(c3)).await?;
        repo.delete_branch(feature).await?;
        assert!(Branch::filter_by_branch_id(feature).first().exec(&mut repo.db).await?.is_none());
        assert!(BranchParents::filter_by_branch_id(feature).first().exec(&mut repo.db).await?.is_none());
        assert!(DeletedBranch::filter_by_branch_id(feature).first().exec(&mut repo.db).await?.is_some());
        Ok(())
    }

    #[tokio::test]
    async fn locks_and_lock_rules_are_stored_as_given() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        let feature = repo.branch("feature", Parent::Branch(main)).await?;
        let f1 = repo.commit(feature, &Tree::new().file("b.png", "b")).await?;

        let rule1 = repo.lock_rule("*.png", &[main], &["main/feature"]).await?;
        let rule2 = repo.lock_rule("!a.png", &[main, feature], &[]).await?;
        assert!(rule1.0 < rule2.0, "lock rules sort in the order they were added");
        let rule1_row = LockRule::get_by_lock_rule_id(&mut repo.db, rule1).await?;
        assert_eq!((rule1_row.pattern.as_str(), rule1_row.excluded_branches), ("*.png", vec!["main/feature".to_string()]));
        let destinations = LockRuleDestinations::all().exec(&mut repo.db).await?
            .into_iter()
            .map(|destination| (destination.lock_rule_id.0, destination.branch_id.0))
            .collect::<Vec<_>>();
        assert_eq!(sorted(destinations), sorted([(rule1.0, main.0), (rule2.0, main.0), (rule2.0, feature.0)]));

        repo.user_id = UserId(uuid::Uuid::from_u128(7));
        let locked_id = repo.lock("a.png", main, feature).await?;
        let locked = Lock::get_by_lock_id(&mut repo.db, locked_id).await?;
        assert_eq!(
            (locked.file_path.to_slash().as_str(), locked.destination_branch_id, locked.holder_branch_id, locked.holder_commit_id, locked.lock_type),
            ("a.png", main, feature, None, LockType::Locked),
        );
        assert_eq!((locked.user_id, locked.workspace_id), (repo.user_id, TEST_WORKSPACE_ID));

        let retained_id = repo.retained_lock("b.png", main, f1).await?;
        let retained = Lock::get_by_lock_id(&mut repo.db, retained_id).await?;
        assert_eq!(
            (retained.file_path.to_slash().as_str(), retained.destination_branch_id, retained.holder_branch_id, retained.holder_commit_id, retained.lock_type),
            ("b.png", main, feature, Some(f1), LockType::Retained),
        );
        Ok(())
    }

    #[tokio::test]
    async fn clones_of_a_repo_s_db_share_it_and_another_repo_is_separate() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let mut other = TestRepo::new().await?;
        let mut clone = repo.db.clone();

        let c1 = repo.commit(repo.main, &first_tree()).await?;
        assert!(Commit::filter_by_commit_id(c1).first().exec(&mut clone).await?.is_some());
        assert!(Commit::all().exec(&mut other.db).await?.is_empty());

        Repository::update_by_repository_id(RepositoryId::ONLY).name("Renamed").exec(&mut clone).await?;
        assert_eq!(Repository::get_by_repository_id(&mut repo.db, RepositoryId::ONLY).await?.name, "Renamed");
        assert_eq!(Repository::get_by_repository_id(&mut other.db, RepositoryId::ONLY).await?.name, "Repository");
        Ok(())
    }

    #[tokio::test]
    async fn a_repo_in_a_workspace_is_what_open_db_opens_and_its_blobs_are_files() -> Result<(), anyhow::Error> {
        let dir = tempfile::tempdir()?;
        let workspace_dir = dir.path().to_path_buf();
        let mut repo = TestRepo::in_workspace(&workspace_dir).await?;
        let tree = Tree::new().file("big.bin", varied_bytes(5_000)).file("a/b.txt", "b");
        let c1 = repo.commit(repo.main, &tree).await?;

        // Opened while the fixture's own handle is open
        let mut db = open_db(&workspace_dir).await?;
        assert!(Commit::filter_by_commit_id(c1).first().exec(&mut db).await?.is_some());

        // And sees what the fixture writes afterwards
        let c2 = repo.commit(repo.main, &tree.clone().without("a")).await?;
        assert!(Commit::filter_by_commit_id(c2).first().exec(&mut db).await?.is_some());

        let blobs_dir = blobs_dir(&workspace_dir);
        for (_, entry) in repo.read_entries(c1).await?.into_values() {
            let FileEntry::File(blob_ids) = entry else { continue };
            for blob_id in blob_ids {
                assert!(Blob::read(&blob_id, &blobs_dir).is_some(), "Blob {blob_id} isn't in {}", blobs_dir.display());
            }
        }

        // The blobs on disk are enough to read the tree back
        repo.blobs.clear();
        assert_eq!(repo.tree(c1).await?, tree);
        Ok(())
    }

    #[tokio::test]
    async fn find_diffs_skips_what_kept_its_file_id() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let tree1 = first_tree();
        let tree2 = tree1.clone().file("a/b.txt", "b changed").file("h/i.txt", "i").without("g.txt");
        let c1 = repo.commit(repo.main, &tree1).await?;
        let c2 = repo.commit(repo.main, &tree2).await?;
        let (root1, root2) = (repo.root_file_id(c1).await?, repo.root_file_id(c2).await?);

        let working_root = Ancestry::get_working_root(&mut repo.db, &Parent::Commit(c2)).await?;
        assert_eq!(working_root.map(|ancestry| ancestry.child_file_id), Some(root2));

        let (mut delete, mut write) = (vec![], vec![]);
        find_diffs(&mut repo.db, &mut delete, &mut write, Some(root1), Some(root2)).await?;
        assert_eq!(delete, ["g.txt"]);
        assert_eq!(sorted(write.into_iter().map(|(path, _)| path)), ["a/b.txt", "h", "h/i.txt"]);
        Ok(())
    }

    proptest::proptest! {
        // Tree paths only use "/", where the fixture's own copy must agree with the one the code under test uses
        #[test]
        fn parent_paths_agree_with_repo_paths(path in "[ab./]{0,16}") {
            proptest::prop_assert_eq!(
                parent_paths(&path).collect::<Vec<_>>(),
                crate::paths::parent_paths(&RepoPath::from_slash(&path)).map(|parent| parent.join("/")).collect::<Vec<_>>(),
            );
        }
    }
}
