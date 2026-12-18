use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};

use crate::{db::{commit::Commit, committedfile::CommittedFile, file::FileId, onetomany::branchparents::Parent}, paths::RepoPath};

#[derive(Serialize, Deserialize, PartialEq, Debug, Default, Clone, toasty::Model)]
#[key(parent_file_id, child_file_id)]
pub struct Ancestry {
    #[index]
    pub creation_time: jiff::Timestamp,
    #[index]
    pub revision: u64,
    pub parent_file_id: FileId,
    pub child_file_id: FileId,
    #[belongs_to(key = child_file_id, references = file_id)]
    #[serde(skip_serializing, default)]
    pub committed_file: toasty::Deferred<CommittedFile>,
}

impl Ancestry {
    // Every row under the folder, each after the rows under it. Works through a list of folders rather than recursing,
    // since a deeply nested tree would otherwise overflow the stack.
    pub async fn get_decendents(db: &mut dyn toasty::Executor, parent_file_id: &FileId, decendents: &mut Vec<Ancestry>) -> Result<(), anyhow::Error> {
        let mut folders = vec![(None, Ancestry::filter_by_parent_file_id(parent_file_id).exec(db).await?.into_iter())];
        while let Some((_, children)) = folders.last_mut() {
            match children.next() {
                Some(child_ancestry) => {
                    let grandchildren = Ancestry::filter_by_parent_file_id(child_ancestry.child_file_id).exec(db).await?.into_iter();
                    folders.push((Some(child_ancestry), grandchildren));
                },
                None => {
                    if let Some((folder_ancestry, _)) = folders.pop() {
                        decendents.extend(folder_ancestry);
                    }
                },
            }
        }
        Ok(())
    }

    // Ancestry.child_file_id is the file_id at the given path
    // Ancestry.parent_file_id is the parent file_id, and one dir up from the given path
    pub async fn get_at_path(db: &mut dyn toasty::Executor, root: &Ancestry, path: &[String]) -> Result<Option<Ancestry>, anyhow::Error> {
        get_at_path_inner(db, path, root).await
    }

    // The root of the commit a workspace is working from, or None if neither its branch nor any it was created from has commits yet
    pub async fn get_working_root(db: &mut dyn toasty::Executor, working_parent: &Parent) -> Result<Option<Ancestry>, anyhow::Error> {
        let commit = match working_parent {
            Parent::Branch(branch_id) => branch_id.get_parent_commit(db).await?,
            Parent::Commit(commit_id) => {
                let Some(commit) = Commit::filter_by_commit_id(commit_id).first().exec(db).await? else {
                    return Err(anyhow::anyhow!("Commit {:?} does not exist", commit_id));
                };
                Some(commit)
            },
        };
        let Some(commit) = commit else { return Ok(None) };

        let Some(root) = Ancestry::filter_by_parent_file_id_and_child_file_id(FileId::ROOT_PARENT, commit.root_file_id).first().exec(db).await? else {
            return Err(anyhow::anyhow!("Ancestry {:?} does not exist", commit.root_file_id));
        };
        Ok(Some(root))
    }

    // given a list of paths, populate the hierarchy up to the give root file_id
    pub async fn get_hierarcy(db: &mut dyn toasty::Executor, root: &Ancestry, paths: &HashSet<RepoPath>) -> Result<HashMap<RepoPath, Ancestry>, anyhow::Error> {
        let mut hierarchy = HashMap::new();
        for path in paths {
            if let Some(ancestry) = Ancestry::get_at_path(db, root, path).await? {
                hierarchy.insert(path.clone(), ancestry);
            }
        }
        Ok(hierarchy)
    }
}

// Looks the path up one folder at a time, without recursing, since a deeply nested tree would otherwise overflow the stack
async fn get_at_path_inner(db: &mut dyn toasty::Executor, path: &[String], root: &Ancestry) -> Result<Option<Ancestry>, anyhow::Error> {
    let mut ancestry = root.clone();
    // Each folder the path is in, outermost first, then the path itself
    for len in 1..=path.len() {
        #[expect(clippy::indexing_slicing, reason = "len is at most the path's length")]
        let folder = &path[..len];
        let mut found = None;
        for child in Ancestry::filter_by_parent_file_id(ancestry.child_file_id).exec(db).await? {
            let child_file = child.committed_file().exec(db).await?;
            if child_file.path != folder { continue; }
            found = Some(child);
            break;
        }
        let Some(child) = found else { return Ok(None) };
        ancestry = child;
    }
    Ok(Some(ancestry))
}
