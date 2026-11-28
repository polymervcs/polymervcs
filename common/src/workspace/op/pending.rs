use std::{collections::{HashMap, HashSet}, fs, path::PathBuf};

use fastcdc::v2020::StreamCDC;
use filetime::FileTime;
use path_slash::PathBufExt;

use crate::{db::{blob::{Blob, BlobId}, blobsize::BlobSize, commit::Commit, committedfile::CommittedFile, diff::find_diffs, file::{FileEntry, FileId}, manytomany::ancestry::Ancestry, onetomany::branchparents::Parent, repository::{Repository, RepositoryId}}, get_workspace, open_db, open_workspace_db, workspace::{ignore::Ignore, manytomany::pendingfile::{PendingFile, PendingFileType}, mergedfile::{MergedFile, MergedPath}}, workspace_absolute_path};

use super::{addfile::add_file, changefile::change_file, deletefile::delete_file, refreshignored::remove_ignored_pending};

pub async fn update_pending_file_to_be_committed(workspace_dir: &PathBuf, to_be_committed: bool, path: String) -> Result<(), anyhow::Error> {
    let mut workspace_db = open_workspace_db(workspace_dir).await?;
    PendingFile::update_by_path(path).to_be_committed(to_be_committed).exec(&mut workspace_db).await?;

    Ok(())
}

pub async fn update_pending_files_to_be_committed(workspace_dir: &PathBuf, to_be_committed: bool, paths: Vec<String>) -> Result<(), anyhow::Error> {
    let mut workspace_db = open_workspace_db(workspace_dir).await?;
    let mut tx = workspace_db.transaction().await?;
    for path in paths {
        PendingFile::update_by_path(path).to_be_committed(to_be_committed).exec(&mut tx).await?;
    }
    tx.commit().await?;

    Ok(())
}

pub async fn refresh_pending(workspace_dir: &PathBuf) -> Result<(), anyhow::Error> {
    let mut workspace_db = open_workspace_db(workspace_dir).await?;
    let workspace = get_workspace(&mut workspace_db).await?;
    let mut db = open_db(workspace_dir).await?;

    let working_commit = match workspace.working_parent {
        Parent::Branch(branch_id) => branch_id.get_parent_commit(&mut db).await?,
        Parent::Commit(commit_id) => Commit::filter_by_commit_id(&commit_id).first().exec(&mut db).await?,
    };

    let merged_files = workspace.merged_files();
    let mut committed_paths = HashSet::new();
    let mut committed_file_ids = HashMap::new();
    if let Some(commit) = &working_commit {
        let mut decendents = vec![];
        Ancestry::get_decendents(&mut db, &commit.root_file_id, &mut decendents, true).await?;
        for ancestry in decendents {
            let path = ancestry.file_path().exec(&mut db).await?;
            match MergedFile::get(merged_files, &path.path) {
                MergedPath::Merged(MergedFile { entry: None, .. }) | MergedPath::InDeletedFolder => continue,
                MergedPath::Merged(_) | MergedPath::Unmerged => {
                    committed_file_ids.insert(PathBuf::from(&path.path), ancestry.child_file_id);
                    committed_paths.insert(PathBuf::from(path.path))
                },
            };
        }
    }
    committed_paths.extend(merged_files.iter().filter(|merged_file| merged_file.entry.is_some()).map(|merged_file| PathBuf::from(&merged_file.path)));

    let mut ignore = Ignore::new(workspace_dir);
    let mut disk_paths = HashSet::new();
    collect_all_children(&mut disk_paths, &mut ignore, &committed_paths, workspace_dir, workspace_dir, false)?;
    let pending_files = workspace.pending_files().exec(&mut workspace_db).await?;
    remove_ignored_pending(&mut workspace_db, &mut ignore, pending_files).await?;

    let added: HashSet<PathBuf> = disk_paths.difference(&committed_paths).cloned().collect();
    for path in &added {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() && added.contains(parent) {
                continue;
            }
        }

        let relative_path = path.to_slash_lossy().to_string();
        let absolute_path = workspace_absolute_path(workspace_dir, &relative_path);
        add_file(workspace_dir, &absolute_path, relative_path).await?;
    }

    for path in committed_paths.difference(&disk_paths) {
        let absolute_path = workspace_absolute_path(workspace_dir, &path.to_slash_lossy().to_string());
        delete_file(workspace_dir, &absolute_path).await?;
    }

    if let Some(commit) = &working_commit {
        let blob_size = Repository::get_by_repository_id(&mut db, RepositoryId::default()).await?.blob_size;
        for path in disk_paths.intersection(&committed_paths) {
            let relative_path = path.to_slash_lossy().to_string();
            let absolute_path = workspace_absolute_path(workspace_dir, &relative_path);
            let meta = fs::metadata(&absolute_path)?;
            if meta.is_dir() {
                continue;
            }

            let is_changed = match MergedFile::get(merged_files, &relative_path) {
                MergedPath::Merged(MergedFile { entry: Some(FileEntry::File(blob_ids)), .. }) => get_blob_ids(&absolute_path, &blob_size)? != *blob_ids,
                MergedPath::Merged(_) => true,
                MergedPath::InDeletedFolder | MergedPath::Unmerged => {
                    let modified_time = FileTime::from_last_modification_time(&meta);
                    let modified_time = jiff::Timestamp::new(modified_time.seconds(), modified_time.nanoseconds() as i32).unwrap();
                    modified_time > commit.creation_time && match committed_file_ids.get(path) {
                        Some(file_id) => match CommittedFile::get_by_file_id(&mut db, file_id).await?.entry.0 {
                            FileEntry::File(blob_ids) => get_blob_ids(&absolute_path, &blob_size)? != blob_ids,
                            FileEntry::Directory => true,
                        },
                        None => true,
                    }
                },
            };
            if is_changed {
                change_file(workspace_dir, &absolute_path).await?;
            }
        }
    }

    Ok(())
}

// Rebuilds the pending changes after the working parent moved without the files on disk changing, e.g.
// because its commit was deleted on the server. The files were in step with the tree at `old_root` plus
// the pending changes, so only paths that differ between that tree and the new one, or that were pending,
// can have changed. Those are compared by content, since modification times say nothing about the new
// working parent.
pub async fn rebuild_pending(workspace_dir: &PathBuf, old_root: Option<FileId>) -> Result<(), anyhow::Error> {
    let mut workspace_db = open_workspace_db(workspace_dir).await?;
    let workspace = get_workspace(&mut workspace_db).await?;
    let mut db = open_db(workspace_dir).await?;
    let blob_size = Repository::get_by_repository_id(&mut db, RepositoryId::default()).await?.blob_size;
    let new_root = Ancestry::get_working_root(&mut db, &workspace.working_parent).await?;

    let old_pending_files = workspace.pending_files().exec(&mut workspace_db).await?;
    let mut paths = HashSet::new();
    for pending_file in &old_pending_files {
        paths.insert(pending_file.path.clone());
        if let PendingFileType::Renamed { renamed_file_id } | PendingFileType::RenamedAndChanged { renamed_and_changed_file_id: renamed_file_id } = &pending_file.pending_file_type {
            paths.insert(PendingFile::renamed_from(&mut db, &pending_file.path, renamed_file_id).await?);
        }
    }
    let (mut delete, mut write) = (vec![], vec![]);
    find_diffs(&mut db, &mut delete, &mut write, new_root.as_ref().map(|root| root.child_file_id), old_root).await?;
    paths.extend(delete);
    paths.extend(write.into_iter().map(|(path, _)| path));

    // Starts over, so renames come back as a delete and an add
    let mut tx = workspace_db.transaction().await?;
    for pending_file in &old_pending_files {
        PendingFile::filter_by_path(&pending_file.path).delete().exec(&mut tx).await?;
    }
    tx.commit().await?;

    let mut added = HashSet::new();
    let mut deleted = HashSet::new();
    let mut changed = vec![];
    for path in paths {
        let absolute_path = workspace_absolute_path(workspace_dir, &path);
        let committed = match &new_root {
            Some(new_root) => Ancestry::get_at_path(&mut db, new_root, &path).await?,
            None => None,
        };
        match (absolute_path.try_exists()?, committed) {
            (true, None) => { added.insert(path); },
            (false, Some(_)) => { deleted.insert(path); },
            (true, Some(ancestry)) => {
                let is_changed = match ancestry.committed_file().exec(&mut db).await?.entry.0 {
                    FileEntry::Directory => !absolute_path.is_dir(),
                    FileEntry::File(blob_ids) => absolute_path.is_dir() || get_blob_ids(&absolute_path, &blob_size)? != blob_ids,
                };
                if is_changed { changed.push(absolute_path); }
            },
            (false, None) => {},
        }
    }

    // Adding or deleting a folder takes everything under it too
    for path in &added {
        if PendingFile::parent_paths(path).any(|parent_path| added.contains(parent_path)) { continue; }
        add_file(workspace_dir, &workspace_absolute_path(workspace_dir, path), path.clone()).await?;
    }
    for path in &deleted {
        if PendingFile::parent_paths(path).any(|parent_path| deleted.contains(parent_path)) { continue; }
        delete_file(workspace_dir, &workspace_absolute_path(workspace_dir, path)).await?;
    }
    for absolute_path in changed {
        change_file(workspace_dir, &absolute_path).await?;
    }

    // Files that were already pending keep whether they're to be committed
    let not_to_be_committed = old_pending_files.iter().filter(|pending_file| !pending_file.to_be_committed).map(|pending_file| pending_file.path.as_str()).collect::<HashSet<_>>();
    for mut pending_file in workspace.pending_files().exec(&mut workspace_db).await? {
        if !not_to_be_committed.contains(pending_file.path.as_str()) { continue; }
        pending_file.update().to_be_committed(false).exec(&mut workspace_db).await?;
    }

    Ok(())
}

// The blobs a commit would split the file into
fn get_blob_ids(path: &PathBuf, blob_size: &BlobSize) -> Result<Vec<BlobId>, anyhow::Error> {
    let source = fs::File::open(path)?;
    StreamCDC::new(source, blob_size.min.try_into()?, blob_size.average.try_into()?, blob_size.max.try_into()?)
        .map(|chunk| Ok(BlobId::new(&chunk?.data)))
        .collect()
}

pub(crate) fn snapshot_entry(path: &PathBuf, blob_size: &BlobSize, blobs_dir: &PathBuf) -> Result<Option<FileEntry>, anyhow::Error> {
    if !path.try_exists()? { return Ok(None); }
    if path.is_dir() { return Ok(Some(FileEntry::Directory)); }

    let source = fs::File::open(path)?;
    let blob_ids = StreamCDC::new(source, blob_size.min.try_into()?, blob_size.average.try_into()?, blob_size.max.try_into()?)
        .map(|chunk| {
            let data = chunk?.data;
            let blob = Blob { blob_id: BlobId::new(&data), bytes: data };
            blob.write_if_new(blobs_dir)?;
            Ok(blob.blob_id)
        })
        .collect::<Result<_, anyhow::Error>>()?;
    Ok(Some(FileEntry::File(blob_ids)))
}

// Leaves out what's ignored and not tracked, without looking inside ignored folders for more than what's tracked there
fn collect_all_children(set: &mut HashSet<PathBuf>, ignore: &mut Ignore, committed_paths: &HashSet<PathBuf>, root_path: &PathBuf, current_path: &PathBuf, in_ignored_folder: bool) -> Result<(), anyhow::Error> {
    for entry in fs::read_dir(current_path)? {
        let path = entry?.path();
        let relative_path = path.strip_prefix(root_path).unwrap().to_path_buf();
        let is_dir = path.is_dir();

        let is_ignored = in_ignored_folder || ignore.matches(&relative_path.to_slash_lossy(), is_dir);
        if is_ignored && !committed_paths.contains(&relative_path) { continue; }

        if is_dir {
            collect_all_children(set, ignore, committed_paths, root_path, &path, is_ignored)?;
        }
        set.insert(relative_path);
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use toasty_driver_turso::Turso;

    use crate::{auth::validation::serverurl::ServerUrl, create_workspace_db, db::{commit::CommitId, committedfile::CommittedFile, filepath::FilePath, user::UserId}, db_dir, db_models, db_path, workspace::workspace::{Workspace, WorkspaceId}};

    use super::*;

    async fn create_root(db: &mut toasty::Db) -> FileId {
        create_entry(db, FileId::default(), "", FileEntry::Directory).await
    }

    async fn create_entry(db: &mut toasty::Db, parent_file_id: FileId, path: &str, entry: FileEntry) -> FileId {
        let creation_time = jiff::Timestamp::now();
        let file_id = FileId::new(&creation_time);
        toasty::create!(CommittedFile { file_id, creation_time, revision: 1, entry: toasty::Json(entry) }).exec(db).await.unwrap();
        toasty::create!(FilePath { file_id, creation_time, revision: 1, path }).exec(db).await.unwrap();
        link(db, parent_file_id, file_id).await;
        file_id
    }

    // Reuses an existing file under another parent directory, like an unchanged file in a later commit
    async fn link(db: &mut toasty::Db, parent_file_id: FileId, child_file_id: FileId) {
        toasty::create!(Ancestry { creation_time: jiff::Timestamp::now(), revision: 1, parent_file_id, child_file_id }).exec(db).await.unwrap();
    }

    // Smaller than the minimum blob size, so it's a single blob
    fn file(content: &str) -> FileEntry {
        FileEntry::File(vec![BlobId::new(content.as_bytes())])
    }

    async fn create_pending(workspace_db: &mut toasty::Db, path: &str, pending_file_type: PendingFileType, to_be_committed: bool) {
        toasty::create!(PendingFile { path, pending_file_type, is_dir: false, to_be_committed, workspace_id: WorkspaceId::default() }).exec(workspace_db).await.unwrap();
    }

    #[tokio::test]
    async fn rebuild_pending_compares_against_the_new_working_parent() {
        let workspace_dir = tempfile::tempdir().unwrap().keep();
        fs::create_dir_all(db_dir(&workspace_dir)).unwrap();
        let mut db = toasty::Db::builder().models(db_models()).build(Turso::file(&db_path(&workspace_dir))).await.unwrap();
        db.push_schema().await.unwrap();
        let now = jiff::Timestamp::now();
        toasty::create!(Repository {
            repository_id: RepositoryId::default(),
            name: "Repository",
            commit_count: 0,
            blob_size: BlobSize { min: 1024, average: 4096, max: 16384 },
            revision: 1,
            pruned_revision: 0,
        }).exec(&mut db).await.unwrap();

        // The commit the workspace falls back to
        let root_1 = create_root(&mut db).await;
        let kept = create_entry(&mut db, root_1, "kept.txt", file("kept")).await;
        create_entry(&mut db, root_1, "changed.txt", file("one")).await;
        create_entry(&mut db, root_1, "removed.txt", file("removed")).await;
        create_entry(&mut db, root_1, "reverted.txt", file("one")).await;
        let dir = create_entry(&mut db, root_1, "dir", FileEntry::Directory).await;
        let inner = create_entry(&mut db, dir, "dir/inner.txt", file("inner")).await;
        toasty::create!(Commit { commit_id: CommitId(1), creation_time: now, message: "", root_file_id: root_1, user_id: UserId::default(), revision: 1 }).exec(&mut db).await.unwrap();

        // The deleted commit the files were in step with
        let root_2 = create_root(&mut db).await;
        link(&mut db, root_2, kept).await;
        link(&mut db, root_2, dir).await;
        create_entry(&mut db, root_2, "changed.txt", file("two")).await;
        let added = create_entry(&mut db, root_2, "added.txt", file("added")).await;
        let reverted = create_entry(&mut db, root_2, "reverted.txt", file("two")).await;

        let mut workspace_db = create_workspace_db(&workspace_dir).await.unwrap();
        toasty::create!(Workspace {
            workspace_id: WorkspaceId::default(),
            active_merge: None,
            user_id: UserId::default(),
            name: "Workspace",
            server_url: ServerUrl { server_url: "http://localhost".to_string() },
            working_parent: Parent::Commit(CommitId(1)),
        }).exec(&mut workspace_db).await.unwrap();

        // The deleted commit's files, then the workspace's own pending changes on top
        for (path, content) in [("kept.txt", "kept"), ("changed.txt", "two"), ("dir/inner.txt", "inner edited"), ("reverted.txt", "one"), ("local.txt", "local")] {
            let path = workspace_dir.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, content).unwrap();
        }
        create_pending(&mut workspace_db, "dir/inner.txt", PendingFileType::Changed { changed_file_id: inner }, true).await;
        create_pending(&mut workspace_db, "added.txt", PendingFileType::Delete { delete_file_id: added }, true).await;
        create_pending(&mut workspace_db, "reverted.txt", PendingFileType::Changed { changed_file_id: reverted }, true).await;
        create_pending(&mut workspace_db, "local.txt", PendingFileType::Add, false).await;

        rebuild_pending(&workspace_dir, Some(root_2)).await.unwrap();

        let workspace = get_workspace(&mut workspace_db).await.unwrap();
        let mut pending_files = workspace.pending_files().exec(&mut workspace_db).await.unwrap().into_iter()
            .map(|pending_file| (pending_file.path, std::mem::discriminant(&pending_file.pending_file_type), pending_file.to_be_committed))
            .collect::<Vec<_>>();
        pending_files.sort_by(|a, b| a.0.cmp(&b.0));

        let changed = std::mem::discriminant(&PendingFileType::Changed { changed_file_id: FileId::default() });
        let delete = std::mem::discriminant(&PendingFileType::Delete { delete_file_id: FileId::default() });
        let add = std::mem::discriminant(&PendingFileType::Add);
        // kept.txt is the same in both, added.txt was added then deleted, and reverted.txt was changed back
        assert_eq!(pending_files, vec![
            ("changed.txt".to_string(), changed, true),
            ("dir/inner.txt".to_string(), changed, true),
            ("local.txt".to_string(), add, false),
            ("removed.txt".to_string(), delete, true),
        ]);

        fs::remove_dir_all(&workspace_dir).unwrap();
    }
}
