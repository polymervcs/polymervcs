use std::collections::{BTreeMap, HashMap, HashSet};

use serde::{Deserialize, Serialize};

use crate::{db::{committedfile::CommittedFile, file::{FileEntry, FileId}, filepath::FilePath, manytomany::ancestry::Ancestry}, paths::name_key};

// The new path comes first so that renames sort by it
#[derive(Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord, Debug, Clone)]
pub struct Rename {
    pub new_path: String,
    pub old_path: String,
}

#[derive(Debug, Default, Clone, PartialEq)]
pub struct TreeChanges {
    pub changed: Vec<String>,
    pub added: Vec<String>,
    pub deleted: Vec<String>,
    pub renamed: Vec<Rename>,
    pub renamed_and_changed: Vec<Rename>,
    pub dir_paths: HashSet<String>,
}

impl TreeChanges {
    pub fn is_empty(&self) -> bool {
        self.changed.is_empty() && self.added.is_empty() && self.deleted.is_empty() && self.renamed.is_empty() && self.renamed_and_changed.is_empty()
    }

    // Where a path in the "to" tree was in the "from" tree, following any renamed folder it's in
    pub fn old_path(&self, path: &str) -> String {
        for renamed_path in std::iter::once(path).chain(FilePath::parent_paths(path)) {
            if let Some(rename) = self.renamed.iter().chain(&self.renamed_and_changed).find(|rename| rename.new_path == renamed_path) {
                return format!("{}{}", rename.old_path, &path[renamed_path.len()..]);
            }
        }
        path.to_string()
    }
}

#[derive(Default)]
struct FoundChanges {
    changed: Vec<String>,
    dir_paths: HashSet<String>,
    added: BTreeMap<String, FileEntry>,
    deleted: BTreeMap<String, FileEntry>,
}

// The trees alone can't tell a rename from a delete and an add, so `renames` gives what was renamed. One that isn't
// an added entry and a deleted entry of the same kind is left as the add and the delete.
pub async fn find_changes(db: &mut dyn toasty::Executor, from_dir_id: Option<FileId>, to_dir_id: Option<FileId>, renames: &[Rename]) -> Result<TreeChanges, anyhow::Error> {
    let mut found = FoundChanges::default();
    collect_changes(db, &mut found, from_dir_id, to_dir_id).await?;
    let FoundChanges { mut changed, mut dir_paths, mut added, mut deleted } = found;
    let mut renamed = vec![];
    let mut renamed_and_changed = vec![];

    // A renamed folder's contents are paired up by name, apart from what a rename of its own says went somewhere else
    let new_paths = renames.iter().map(|rename| rename.new_path.as_str()).collect::<HashSet<_>>();
    let old_paths = renames.iter().map(|rename| rename.old_path.as_str()).collect::<HashSet<_>>();
    let renamed_on_its_own = |path: &str, renamed_dir: &str, renamed_paths: &HashSet<&str>| std::iter::once(path)
        .chain(FilePath::parent_paths(path))
        .take_while(|path| *path != renamed_dir)
        .any(|path| renamed_paths.contains(path));

    for rename in renames {
        let Rename { new_path, old_path } = rename;
        let (Some(new_entry), Some(old_entry)) = (added.get(new_path), deleted.get(old_path)) else {
            dioxus::prelude::warn!("Ignoring the rename of {old_path} to {new_path}, which isn't a delete and an add");
            continue;
        };
        if new_entry.is_dir() != old_entry.is_dir() {
            dioxus::prelude::warn!("Ignoring the rename of {old_path} to {new_path}, which changes it between a file and a folder");
            continue;
        }
        let is_dir = new_entry.is_dir();
        let is_changed = new_entry != old_entry;
        added.remove(new_path);
        deleted.remove(old_path);

        if !is_dir {
            match is_changed {
                true => renamed_and_changed.push(rename.clone()),
                false => renamed.push(rename.clone()),
            }
            continue;
        }

        // The folder's contents moved with it, so only what's different from before counts as changed
        let under_new_dir = added.keys()
            .filter(|path| FilePath::parent_paths(path).any(|parent_path| parent_path == new_path))
            .cloned()
            .collect::<Vec<_>>();
        for new_child_path in under_new_dir {
            let old_child_path = format!("{old_path}{}", &new_child_path[new_path.len()..]);
            if renamed_on_its_own(&new_child_path, new_path, &new_paths) || renamed_on_its_own(&old_child_path, old_path, &old_paths) { continue; }
            let Some(old_entry) = deleted.remove(&old_child_path) else { continue; };
            let Some(new_entry) = added.remove(&new_child_path) else { continue; };
            if new_entry != old_entry {
                if new_entry.is_dir() { dir_paths.insert(new_child_path.clone()); }
                changed.push(new_child_path);
            }
        }

        dir_paths.insert(new_path.clone());
        renamed.push(rename.clone());
    }

    changed.sort();
    renamed.sort();
    renamed_and_changed.sort();
    dir_paths.extend(added.iter().chain(&deleted).filter(|(_, entry)| entry.is_dir()).map(|(path, _)| path.clone()));
    Ok(TreeChanges {
        changed,
        added: added.into_keys().collect(),
        deleted: deleted.into_keys().collect(),
        renamed,
        renamed_and_changed,
        dir_paths,
    })
}

pub async fn find_entries(db: &mut dyn toasty::Executor, root_dir_id: Option<FileId>, paths: &HashSet<String>) -> Result<HashMap<String, FileEntry>, anyhow::Error> {
    let folders = paths.iter().flat_map(|path| FilePath::parent_paths(path)).collect::<HashSet<_>>();
    let mut found = HashMap::new();
    let mut dir_ids = vec![root_dir_id];
    while let Some(dir_id) = dir_ids.pop() {
        for (path, ancestry) in get_children_by_path(db, dir_id).await? {
            if folders.contains(path.as_str()) {
                dir_ids.push(Some(ancestry.child_file_id));
            }
            if paths.contains(&path) {
                found.insert(ancestry.child_file_id, path);
            }
        }
    }

    let mut entries = get_entries(db, found.keys().copied().collect()).await?;
    found.into_iter()
        .map(|(file_id, path)| match entries.remove(&file_id) {
            Some(entry) => Ok((path, entry)),
            None => Err(anyhow::anyhow!("CommittedFile {:?} not found", file_id)),
        })
        .collect()
}

// Works through a list of directories rather than recursing, since the server runs this on every commit and a deeply
// nested tree would otherwise overflow the stack
async fn collect_changes(db: &mut dyn toasty::Executor, found: &mut FoundChanges, from_dir_id: Option<FileId>, to_dir_id: Option<FileId>) -> Result<(), anyhow::Error> {
    let mut dir_ids = vec![(from_dir_id, to_dir_id)];
    while let Some((from_dir_id, to_dir_id)) = dir_ids.pop() {
        if from_dir_id == to_dir_id { continue; }

        let from_children = get_children(db, from_dir_id).await?;
        let to_children   = get_children(db, to_dir_id).await?;

        // Unchanged files and directories keep their FileId, and a FileId has the one path, so only the others'
        // paths and entries are needed. A big directory with a few changes then skips nearly all of its lookups.
        let from_file_ids = from_children.iter().map(|ancestry| ancestry.child_file_id).collect::<HashSet<_>>();
        let to_file_ids = to_children.iter().map(|ancestry| ancestry.child_file_id).collect::<HashSet<_>>();
        let from_children = from_children.into_iter().filter(|ancestry| !to_file_ids.contains(&ancestry.child_file_id)).collect::<Vec<_>>();
        let to_children = to_children.into_iter().filter(|ancestry| !from_file_ids.contains(&ancestry.child_file_id)).collect::<Vec<_>>();
        let changed_file_ids = from_children.iter().chain(&to_children).map(|ancestry| ancestry.child_file_id).collect::<Vec<_>>();
        let mut paths = get_paths(db, changed_file_ids.clone()).await?;
        let entries = get_entries(db, changed_file_ids).await?;
        let entry = |file_id: &FileId| entries.get(file_id).cloned().ok_or_else(|| anyhow::anyhow!("CommittedFile {:?} not found", file_id));
        let mut by_path = |children: Vec<Ancestry>| children.into_iter()
            .map(|ancestry| match paths.remove(&ancestry.child_file_id) {
                Some(path) => Ok((path, ancestry)),
                None => Err(anyhow::anyhow!("Path with {:?} not found", ancestry.child_file_id)),
            })
            .collect::<Result<HashMap<_, _>, anyhow::Error>>();
        let from_children = by_path(from_children)?;
        let to_children = by_path(to_children)?;

        for (from_path, from_ancestry) in &from_children {
            if to_children.contains_key(from_path) { continue; }

            let from_entry = entry(&from_ancestry.child_file_id)?;
            if from_entry.is_dir() {
                dir_ids.push((Some(from_ancestry.child_file_id), None));
            }
            found.deleted.insert(from_path.clone(), from_entry);
        }

        for (path, to_ancestry) in to_children {
            let Some(from_ancestry) = from_children.get(&path) else {
                let to_entry = entry(&to_ancestry.child_file_id)?;
                if to_entry.is_dir() {
                    dir_ids.push((None, Some(to_ancestry.child_file_id)));
                }
                found.added.insert(path, to_entry);
                continue;
            };

            let from_entry = entry(&from_ancestry.child_file_id)?;
            let to_entry   = entry(&to_ancestry.child_file_id)?;
            if from_entry != to_entry {
                if to_entry.is_dir() { found.dir_paths.insert(path.clone()); }
                found.changed.push(path);
            }
            dir_ids.push((from_entry.is_dir().then_some(from_ancestry.child_file_id), to_entry.is_dir().then_some(to_ancestry.child_file_id)));
        }
    }

    Ok(())
}

/// Paths in the "to" tree that are one name on some file system ([`name_key()`], so `Readme.md` and `README.md`), or
/// are exactly the same path, where at least one of them wasn't in its folder in the "from" tree. Each group of such
/// paths gives a pair of its first path with each of the others, and the list is sorted.
///
/// Only names that weren't there before can make a new collision, so only folders that differ between the trees are
/// looked in, and only those that gained a name have their unchanged names read too. A collision the "from" tree
/// already had isn't reported. Works through a list of folders rather than recursing, as [`find_changes`] does.
pub async fn find_name_collisions(db: &mut dyn toasty::Executor, from_dir_id: Option<FileId>, to_dir_id: Option<FileId>) -> Result<Vec<(String, String)>, anyhow::Error> {
    let mut collisions = vec![];
    let mut dir_ids = vec![(from_dir_id, to_dir_id)];
    while let Some((from_dir_id, to_dir_id)) = dir_ids.pop() {
        if from_dir_id == to_dir_id { continue; }

        let from_children = get_children(db, from_dir_id).await?;
        let to_children = get_children(db, to_dir_id).await?;

        // As in `collect_changes`, a child that kept its FileId kept its path, so only the others are looked up first
        let from_file_ids = from_children.iter().map(|ancestry| ancestry.child_file_id).collect::<HashSet<_>>();
        let to_file_ids = to_children.iter().map(|ancestry| ancestry.child_file_id).collect::<HashSet<_>>();
        let replaced = from_children.into_iter().map(|ancestry| ancestry.child_file_id).filter(|file_id| !to_file_ids.contains(file_id)).collect::<Vec<_>>();
        let (unchanged, new) = to_children.into_iter()
            .map(|ancestry| ancestry.child_file_id)
            .partition::<Vec<_>, _>(|file_id| from_file_ids.contains(file_id));
        if new.is_empty() { continue; }

        let looked_up = replaced.iter().chain(&new).copied().collect::<Vec<_>>();
        let mut paths = get_paths(db, looked_up.clone()).await?;
        let entries = get_entries(db, looked_up).await?;
        let mut path_and_entry = |file_id: &FileId| match (paths.remove(file_id), entries.get(file_id)) {
            (Some(path), Some(entry)) => Ok((path, entry.is_dir())),
            (None, _) => Err(anyhow::anyhow!("Path with {:?} not found", file_id)),
            (Some(_), None) => Err(anyhow::anyhow!("CommittedFile {:?} not found", file_id)),
        };
        let mut replaced_by_path = HashMap::new();
        for file_id in &replaced {
            let (path, is_dir) = path_and_entry(file_id)?;
            replaced_by_path.insert(path, (*file_id, is_dir));
        }
        let new = new.iter().map(|file_id| Ok((*file_id, path_and_entry(file_id)?))).collect::<Result<Vec<_>, anyhow::Error>>()?;

        // A new name is one the folder didn't have, or one two of its new children have
        let mut new_names = HashSet::new();
        let mut seen = HashSet::new();
        for (file_id, (path, is_dir)) in &new {
            if !replaced_by_path.contains_key(path) || !seen.insert(path) {
                new_names.insert(path.clone());
            }
            if *is_dir {
                let from_dir_id = replaced_by_path.get(path).filter(|(_, was_dir)| *was_dir).map(|(file_id, _)| *file_id);
                dir_ids.push((from_dir_id, Some(*file_id)));
            }
        }
        if new_names.is_empty() { continue; }

        let mut by_key = HashMap::<String, Vec<String>>::new();
        let unchanged_paths = get_paths(db, unchanged.clone()).await?;
        for file_id in &unchanged {
            let Some(path) = unchanged_paths.get(file_id) else {
                return Err(anyhow::anyhow!("Path with {:?} not found", file_id));
            };
            by_key.entry(name_key(name(path))).or_default().push(path.clone());
        }
        for (_, (path, _)) in new {
            by_key.entry(name_key(name(&path))).or_default().push(path);
        }
        for mut same_name in by_key.into_values() {
            if same_name.len() < 2 || !same_name.iter().any(|path| new_names.contains(path)) { continue; }
            same_name.sort();
            let first = same_name.remove(0);
            collisions.extend(same_name.into_iter().map(|path| (first.clone(), path)));
        }
    }

    collisions.sort();
    Ok(collisions)
}

// The last name in `path`
fn name(path: &str) -> &str {
    path.rsplit_once('/').map_or(path, |(_, name)| name)
}

// Finds what has to change on disk to turn the "from" directory into the "to" directory. A None directory is an empty tree.
// `delete` gets the topmost paths that have to be removed, and `write` gets every entry that has to be (re)written.
// Deletes have to be applied before writes, since a path can be deleted and then rewritten as a different kind of entry.
// Works through a list of directories rather than recursing, since a deeply nested tree would otherwise overflow the stack.
pub async fn find_diffs(
    db: &mut dyn toasty::Executor,
    delete: &mut Vec<String>,
    write: &mut Vec<(String, FileEntry)>,
    from_dir_id: Option<FileId>,
    to_dir_id: Option<FileId>,
) -> Result<(), anyhow::Error> {
    let mut dir_ids = vec![(from_dir_id, to_dir_id)];
    while let Some((from_dir_id, to_dir_id)) = dir_ids.pop() {
        if from_dir_id == to_dir_id { continue; }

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
                (true, true) => dir_ids.push((Some(from_ancestry.child_file_id), Some(to_ancestry.child_file_id))),
                (false, false) => write.push((path, to_entry)),
                // Changed between a file and a directory
                _ => {
                    delete.push(path.clone());
                    add_writes(db, write, path, &to_ancestry.child_file_id, to_entry).await?;
                },
            }
        }
    }

    Ok(())
}

// IN lists are cheaper per item than a query for each, but in debug builds get slower per item past about this many
const IN_LIST_CHUNK_SIZE: usize = 100;

async fn get_children(db: &mut dyn toasty::Executor, dir_id: Option<FileId>) -> Result<Vec<Ancestry>, anyhow::Error> {
    match dir_id {
        Some(dir_id) => Ok(Ancestry::filter_by_parent_file_id(dir_id).exec(db).await?),
        None => Ok(vec![]),
    }
}

async fn get_children_by_path(db: &mut dyn toasty::Executor, dir_id: Option<FileId>) -> Result<HashMap<String, Ancestry>, anyhow::Error> {
    let children = get_children(db, dir_id).await?;
    let mut paths = get_paths(db, children.iter().map(|ancestry| ancestry.child_file_id).collect()).await?;

    let mut lookup = HashMap::new();
    for ancestry in children {
        let Some(path) = paths.remove(&ancestry.child_file_id) else {
            return Err(anyhow::anyhow!("Path with {:?} not found", ancestry.child_file_id));
        };
        lookup.insert(path, ancestry);
    }
    Ok(lookup)
}

// Looked up in batches, rather than with a query for each file
async fn get_paths(db: &mut dyn toasty::Executor, file_ids: Vec<FileId>) -> Result<HashMap<FileId, String>, anyhow::Error> {
    // Newtype paths only support `in_list` on their wrapped column, hence `.0` and `.inner()` to reach it.
    let file_ids = file_ids.into_iter().map(|file_id| file_id.0).collect::<Vec<_>>();
    let mut paths = HashMap::new();
    for file_ids in file_ids.chunks(IN_LIST_CHUNK_SIZE) {
        paths.extend(FilePath::filter(FilePath::fields().file_id().inner().in_list(file_ids.to_vec())).exec(db).await?
            .into_iter()
            .map(|file_path| (file_path.file_id, file_path.path)));
    }
    Ok(paths)
}

// Looked up in batches, rather than with a query for each file
async fn get_entries(db: &mut dyn toasty::Executor, file_ids: Vec<FileId>) -> Result<HashMap<FileId, FileEntry>, anyhow::Error> {
    let file_ids = file_ids.into_iter().map(|file_id| file_id.0).collect::<Vec<_>>();
    let mut entries = HashMap::new();
    for file_ids in file_ids.chunks(IN_LIST_CHUNK_SIZE) {
        entries.extend(CommittedFile::filter(CommittedFile::fields().file_id().inner().in_list(file_ids.to_vec())).exec(db).await?
            .into_iter()
            .map(|committed_file| (committed_file.file_id, committed_file.entry.0)));
    }
    Ok(entries)
}

// Adds the entry and, if it's a directory, everything under it
pub(crate) async fn add_writes(db: &mut dyn toasty::Executor, write: &mut Vec<(String, FileEntry)>, path: String, file_id: &FileId, entry: FileEntry) -> Result<(), anyhow::Error> {
    let is_dir = entry.is_dir();
    write.push((path, entry));
    if !is_dir { return Ok(()) };

    let mut decendents = vec![];
    Ancestry::get_decendents(db, file_id, &mut decendents).await?;
    for decendent in decendents {
        let path = decendent.file_path().exec(db).await?.path;
        let entry = decendent.committed_file().exec(db).await?.entry.0;
        write.push((path, entry));
    }
    Ok(())
}

#[cfg(test)]
#[path = "../../../test/common/unit/db/diff.rs"]
mod tests;
