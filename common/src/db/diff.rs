use std::{collections::HashMap, future::Future, pin::Pin};

use crate::db::{file::{FileEntry, FileId}, manytomany::ancestry::Ancestry};

// Finds what has to change on disk to turn the "from" directory into the "to" directory. A None directory is an empty tree.
// `delete` gets the topmost paths that have to be removed, and `write` gets every entry that has to be (re)written.
// Deletes have to be applied before writes, since a path can be deleted and then rewritten as a different kind of entry.
pub fn find_diffs<'a>(
    db: &'a mut dyn toasty::Executor,
    delete: &'a mut Vec<String>,
    write: &'a mut Vec<(String, FileEntry)>,
    from_dir_id: Option<FileId>,
    to_dir_id: Option<FileId>,
) -> Pin<Box<dyn Future<Output = Result<(), anyhow::Error>> + Send + 'a>> {
    Box::pin(async move {
        if from_dir_id == to_dir_id { return Ok(()) };

        let from_children = get_children_by_path(db, from_dir_id).await?;
        let to_children   = get_children_by_path(db, to_dir_id).await?;

        // if in "from" but not in "to", file was deleted
        for from_path in from_children.keys() {
            if !to_children.contains_key(from_path) {
                delete.push(from_path.clone());
            }
        }

        for (path, to_ancestry) in to_children {
            // if not in "from" but in "to", file was created
            let Some(from_ancestry) = from_children.get(&path) else {
                let to_entry = to_ancestry.committed_file().exec(db).await?.entry.0;
                add_writes(db, write, path, &to_ancestry.child_file_id, to_entry).await?;
                continue;
            };

            // Unchanged files and directories keep their FileId
            if from_ancestry.child_file_id == to_ancestry.child_file_id { continue; }

            let from_entry = from_ancestry.committed_file().exec(db).await?.entry.0;
            let to_entry   = to_ancestry.committed_file().exec(db).await?.entry.0;
            match (from_entry.is_dir(), to_entry.is_dir()) {
                (true, true) => find_diffs(db, delete, write, Some(from_ancestry.child_file_id), Some(to_ancestry.child_file_id)).await?,
                (false, false) => write.push((path, to_entry)),
                // Changed between a file and a directory
                _ => {
                    delete.push(path.clone());
                    add_writes(db, write, path, &to_ancestry.child_file_id, to_entry).await?;
                },
            }
        }

        Ok(())
    })
}

async fn get_children_by_path(db: &mut dyn toasty::Executor, dir_id: Option<FileId>) -> Result<HashMap<String, Ancestry>, anyhow::Error> {
    let mut lookup = HashMap::new();
    let Some(dir_id) = dir_id else { return Ok(lookup) };

    for ancestry in Ancestry::filter_by_parent_file_id(&dir_id).exec(db).await? {
        let path = ancestry.file_path().exec(db).await?;
        lookup.insert(path.path, ancestry);
    }
    Ok(lookup)
}

// Adds the entry and, if it's a directory, everything under it
pub(crate) async fn add_writes(db: &mut dyn toasty::Executor, write: &mut Vec<(String, FileEntry)>, path: String, file_id: &FileId, entry: FileEntry) -> Result<(), anyhow::Error> {
    let is_dir = entry.is_dir();
    write.push((path, entry));
    if !is_dir { return Ok(()) };

    let mut decendents = vec![];
    Ancestry::get_decendents(db, file_id, &mut decendents, true).await?;
    for decendent in decendents {
        let path = decendent.file_path().exec(db).await?.path;
        let entry = decendent.committed_file().exec(db).await?.entry.0;
        write.push((path, entry));
    }
    Ok(())
}

#[cfg(all(test, feature = "non-wasm"))]
mod tests {
    use toasty_driver_turso::Turso;

    use crate::{db::{blob::BlobId, committedfile::CommittedFile, filepath::FilePath}, db_models};

    use super::*;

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

    fn file(content: &str) -> FileEntry {
        FileEntry::File(vec![BlobId::new(content.as_bytes())])
    }

    async fn diffs(db: &mut toasty::Db, from: Option<FileId>, to: Option<FileId>) -> (Vec<String>, Vec<(String, FileEntry)>) {
        let (mut delete, mut write) = (vec![], vec![]);
        find_diffs(db, &mut delete, &mut write, from, to).await.unwrap();
        delete.sort();
        write.sort_by(|a, b| a.0.cmp(&b.0));
        (delete, write)
    }

    #[tokio::test]
    async fn find_diffs_between_trees() {
        let mut db = toasty::Db::builder().models(db_models()).build(Turso::in_memory()).await.unwrap();
        db.push_schema().await.unwrap();

        let from = create_entry(&mut db, FileId::default(), "", FileEntry::Directory).await;
        create_entry(&mut db, from, "changed.txt", file("old")).await;
        create_entry(&mut db, from, "deleted.txt", file("deleted")).await;
        let unchanged = create_entry(&mut db, from, "unchanged", FileEntry::Directory).await;
        create_entry(&mut db, unchanged, "unchanged/file.txt", file("unchanged")).await;
        create_entry(&mut db, from, "file_to_dir", file("file")).await;
        let dir_to_file = create_entry(&mut db, from, "dir_to_file", FileEntry::Directory).await;
        create_entry(&mut db, dir_to_file, "dir_to_file/child.txt", file("child")).await;

        let to = create_entry(&mut db, FileId::default(), "", FileEntry::Directory).await;
        create_entry(&mut db, to, "changed.txt", file("new")).await;
        link(&mut db, to, unchanged).await;
        let file_to_dir = create_entry(&mut db, to, "file_to_dir", FileEntry::Directory).await;
        create_entry(&mut db, file_to_dir, "file_to_dir/child.txt", file("child")).await;
        create_entry(&mut db, to, "dir_to_file", file("file")).await;
        let created = create_entry(&mut db, to, "created", FileEntry::Directory).await;
        let created_nested = create_entry(&mut db, created, "created/nested", FileEntry::Directory).await;
        create_entry(&mut db, created_nested, "created/nested/file.txt", file("created")).await;

        assert_eq!(diffs(&mut db, Some(from), Some(to)).await, (
            vec!["deleted.txt".to_string(), "dir_to_file".to_string(), "file_to_dir".to_string()],
            vec![
                ("changed.txt".to_string(), file("new")),
                ("created".to_string(), FileEntry::Directory),
                ("created/nested".to_string(), FileEntry::Directory),
                ("created/nested/file.txt".to_string(), file("created")),
                ("dir_to_file".to_string(), file("file")),
                ("file_to_dir".to_string(), FileEntry::Directory),
                ("file_to_dir/child.txt".to_string(), file("child")),
            ],
        ));

        // To and from an empty tree, e.g. a branch without any commits
        let (delete, write) = diffs(&mut db, None, Some(to)).await;
        assert!(delete.is_empty());
        assert_eq!(write.len(), 9);
        let (delete, write) = diffs(&mut db, Some(from), None).await;
        assert_eq!(delete, vec!["changed.txt", "deleted.txt", "dir_to_file", "file_to_dir", "unchanged"]);
        assert!(write.is_empty());

        assert_eq!(diffs(&mut db, Some(from), Some(from)).await, (vec![], vec![]));
        assert_eq!(diffs(&mut db, None, None).await, (vec![], vec![]));
    }
}
