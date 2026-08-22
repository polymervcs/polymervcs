use std::{collections::{HashMap, HashSet}, future::Future, path::PathBuf, pin::Pin};

use ignorable::PartialEq;
use serde::{Deserialize, Serialize};

use crate::{db::{committedfile::CommittedFile, file::FileId, filepath::FilePath}, pvcserror::PVCSError};

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone, toasty::Model)]
#[key(parent_file_id, child_file_id)]
pub struct Ancestry {
    #[index]
    pub creation_time: jiff::Timestamp,
    pub parent_file_id: FileId,
    pub child_file_id: FileId,
    #[belongs_to(key = child_file_id, references = file_id)]
    #[ignored(PartialEq)]
    #[serde(skip_serializing, default)]
    pub committed_file: toasty::Deferred<CommittedFile>,
    #[belongs_to(key = child_file_id, references = file_id)]
    #[ignored(PartialEq)]
    #[serde(skip_serializing, default)]
    pub file_path: toasty::Deferred<FilePath>,
}

impl Ancestry {
    pub fn get_decendents<'a>(db: &'a mut dyn toasty::Executor, parent_file_id: &'a FileId, decendents: &'a mut Vec<Ancestry>, recurse: bool) -> Pin<Box<dyn Future<Output = Result<(), PVCSError>> + Send + 'a>> {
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
    pub async fn get_at_path(db: &mut dyn toasty::Executor, root: &Ancestry, path: &String) -> Result<Option<Ancestry>, PVCSError> {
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

    // given a list of paths, populate the hierarchy up to the give root file_id
    pub async fn get_hierarcy(db: &mut dyn toasty::Executor, root: &Ancestry, paths: &HashSet<String>) -> Result<HashMap<String, Ancestry>, PVCSError> {
        let mut hierarchy = HashMap::new();
        for path in paths {
            if let Some(ancestry) = Ancestry::get_at_path(db, root, path).await? {
                hierarchy.insert(path.clone(), ancestry);
            }
        }
        Ok(hierarchy)
    }
}

fn get_at_path_inner<'a>(db: &'a mut dyn toasty::Executor, hierarchy: &'a mut Vec<PathBuf>, ancestry: &'a Ancestry) -> Pin<Box<dyn Future<Output = Result<Option<Ancestry>, PVCSError>> + Send + 'a>> {
    Box::pin(async move {
        let ancestry = if let Some(last) = hierarchy.pop() {
            let mut found = None;
            for child in Ancestry::filter_by_parent_file_id(&ancestry.child_file_id).exec(db).await? {
                let path = child.file_path().exec(db).await?;
                if path.file_path != last.to_str().unwrap() { continue; }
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
