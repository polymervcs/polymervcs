use std::{collections::{HashMap, HashSet}, future::Future, path::PathBuf, pin::Pin};

use serde::{Deserialize, Serialize};

use crate::db::{commit::Commit, committedfile::CommittedFile, file::FileId, filepath::FilePath, onetomany::branchparents::Parent};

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
    #[belongs_to(key = child_file_id, references = file_id)]
    #[serde(skip_serializing, default)]
    pub file_path: toasty::Deferred<FilePath>,
}

impl Ancestry {
    pub fn get_decendents<'a>(db: &'a mut dyn toasty::Executor, parent_file_id: &'a FileId, decendents: &'a mut Vec<Ancestry>, recurse: bool) -> Pin<Box<dyn Future<Output = Result<(), anyhow::Error>> + Send + 'a>> {
        Box::pin(async move {
            for child_ancestry in Ancestry::filter_by_parent_file_id(parent_file_id).exec(db).await? {
                Ancestry::get_decendents(db, &child_ancestry.child_file_id, decendents, recurse).await?;
                decendents.push(child_ancestry);
            }
            Ok(())
        })
    }

    // Ancestry.child_file_id is the file_id at the given path
    // Ancestry.parent_file_id is the parent file_id, and one dir up from the given path
    pub async fn get_at_path(db: &mut dyn toasty::Executor, root: &Ancestry, path: &String) -> Result<Option<Ancestry>, anyhow::Error> {
        let mut hierarchy = vec![];
        {
            let mut path_buf = PathBuf::from(path);
            hierarchy.push(path_buf.clone());
            while path_buf.pop() {
                hierarchy.push(path_buf.clone());
            }
            hierarchy.pop(); // don't include the empty root
        }
        get_at_path_inner(db, &mut hierarchy, root).await
    }

    // The root of the commit a workspace is working from, or None if neither its branch nor any it was created from has commits yet
    pub async fn get_working_root(db: &mut dyn toasty::Executor, working_parent: &Parent) -> Result<Option<Ancestry>, anyhow::Error> {
        let commit = match working_parent {
            Parent::Branch(branch_id) => branch_id.get_parent_commit(db).await?,
            Parent::Commit(commit_id) => {
                let Some(commit) = Commit::filter_by_commit_id(commit_id).first().exec(db).await? else {
                    return Err(anyhow::anyhow!("Commit {:?} does not exist", &commit_id));
                };
                Some(commit)
            },
        };
        let Some(commit) = commit else { return Ok(None) };

        let Some(root) = Ancestry::filter_by_parent_file_id_and_child_file_id(&FileId::default(), &commit.root_file_id).first().exec(db).await? else {
            return Err(anyhow::anyhow!("Ancestry {:?} does not exist", &commit.root_file_id));
        };
        Ok(Some(root))
    }

    // given a list of paths, populate the hierarchy up to the give root file_id
    pub async fn get_hierarcy(db: &mut dyn toasty::Executor, root: &Ancestry, paths: &HashSet<String>) -> Result<HashMap<String, Ancestry>, anyhow::Error> {
        let mut hierarchy = HashMap::new();
        for path in paths {
            if let Some(ancestry) = Ancestry::get_at_path(db, root, path).await? {
                hierarchy.insert(path.clone(), ancestry);
            }
        }
        Ok(hierarchy)
    }
}

fn get_at_path_inner<'a>(db: &'a mut dyn toasty::Executor, hierarchy: &'a mut Vec<PathBuf>, ancestry: &'a Ancestry) -> Pin<Box<dyn Future<Output = Result<Option<Ancestry>, anyhow::Error>> + Send + 'a>> {
    Box::pin(async move {
        let ancestry = if let Some(last) = hierarchy.pop() {
            let mut found = None;
            for child in Ancestry::filter_by_parent_file_id(&ancestry.child_file_id).exec(db).await? {
                let path = child.file_path().exec(db).await?;
                if path.path != last.to_str().unwrap() { continue; }
                found = get_at_path_inner(db, hierarchy, &child).await?;
                break;
            }
            found
        } else {
            Some(ancestry.clone())
        };
        Ok(ancestry)
    })
}
