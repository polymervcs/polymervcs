use std::{collections::{HashMap, HashSet}, path::PathBuf};

use itertools::Itertools;
use native_db::{transaction::RTransaction, *};
use native_model::{native_model, Model};
use serde::{Deserialize, Serialize};

use crate::{db::{file::FileId, path::Path}, pvcserror::PVCSError};

#[derive(Serialize, Deserialize, PartialEq, Eq, Hash, Debug, Clone)]
#[native_model(id = 10, version = 1)]
#[native_db(primary_key(primary -> AncestryPair))]
pub struct Ancestry {
    #[secondary_key]
    pub parent_file_id: Option<FileId>,
    #[secondary_key]
    pub child_file_id: FileId,
}

#[derive(Serialize, Deserialize, PartialEq, Eq, Hash, Debug, Clone)]
#[native_model(id = 11, version = 1)]
struct AncestryPair {
    pub parent_file_id: Option<FileId>,
    pub child_file_id: FileId,
}

impl ToKey for AncestryPair {
    fn to_key(&self) -> Key {
        Key::new(native_model::encode(self).unwrap())
    }

    fn key_names() -> Vec<String> {
        vec!["AncestryPair".to_string()]
    }
}

impl Ancestry {
    fn primary(&self) -> AncestryPair {
        AncestryPair {
            parent_file_id: self.parent_file_id,
            child_file_id: self.child_file_id,
        }
    }

    pub fn get<'a>(r: &RTransaction<'a>, parent_file_id: &Option<FileId>, child_file_id: &FileId) -> Result<Option<Ancestry>, PVCSError> {
        Ok(r.get().primary(AncestryPair{ parent_file_id: *parent_file_id, child_file_id: *child_file_id })?)
    }

    pub fn get_children<'a>(r: &RTransaction<'a>, parent_file_id: &FileId) -> Result<Vec<Ancestry>, PVCSError> {
        Ok(r.scan().secondary::<Ancestry>(AncestryKey::parent_file_id)?
            .start_with(Some(parent_file_id))?
            .try_collect()?
        )
    }

    pub fn get_child_at_path<'a>(r: &RTransaction<'a>, parent_file_id: &FileId, full_path: &String) -> Result<Option<Ancestry>, PVCSError> {
        let children: Vec<Ancestry> = r.scan().secondary::<Ancestry>(AncestryKey::parent_file_id)?
            .start_with(Some(parent_file_id))?
            .try_collect()?;

        for child in children {
            let Some(path) = Path::get(&r, &child.child_file_id)? else {
                return Err(PVCSError::PathError(format!("Path with {:?} not found", &child.child_file_id)));
            };
        }

        Ok(None)
    }

    pub fn get_decendents<'a>(db_r: &RTransaction<'a>, parent_file_id: &FileId, decendents: &mut Vec<Ancestry>, recurse: bool) -> Result<(), PVCSError> {
        for child_ancestry in Ancestry::get_children(&db_r, &parent_file_id)? {
            Ancestry::get_decendents(&db_r, &child_ancestry.child_file_id, decendents, recurse)?;
            decendents.push(child_ancestry);
        }
        Ok(())
    }

    // Ancestry.child_file_id is the file_id at the given path
    // Ancestry.parent_file_id is the parent file_id, and one dir up from the given path
    pub fn get_at_path<'a>(r: &RTransaction<'a>, root: &Ancestry, path: &String) -> Result<Option<Ancestry>, PVCSError> {
        fn get_at_path_inner<'a>(db_r: &RTransaction<'a>, hierarchy: &mut Vec<PathBuf>, ancestry: &Ancestry) -> Result<Option<Ancestry>, PVCSError> {
            let ancestry = if let Some(last) = hierarchy.pop() {
                for child in Ancestry::get_children(db_r, &ancestry.child_file_id)? {
                    let Some(path) = Path::get(&db_r, &child.child_file_id)? else {
                        return Err(PVCSError::PathError(format!("Path with {:?} not found", &child.child_file_id)));
                    };
                    if path.path != last.to_str().unwrap() { continue; }
                    return get_at_path_inner(db_r, hierarchy, &child)
                }
                None
            } else {
                Some(ancestry)
            };
            Ok(ancestry.cloned())
        }
        
        let mut hierarchy = vec![];
        {
            println!("full path: {:?}", path);
            let mut path_buf = PathBuf::from(path);
            hierarchy.push(path_buf.clone());
            while path_buf.pop() {
                hierarchy.push(path_buf.clone());
            }
            hierarchy.pop(); // don't include the empty root
        }
        println!("hierarcy: {:?}", &hierarchy);
        get_at_path_inner(r, &mut hierarchy, root)
    }

    // given a list of paths, populate the hierarchy up to the give root file_id
    pub fn get_hierarcy<'a>(db_r: &RTransaction<'a>, root: &Ancestry, paths: &HashSet<String>) -> Result<HashMap<String, Ancestry>, PVCSError> {
        
        let mut hierarchy = HashMap::new();
        fn get_hierarcy_inner<'a>(db_r: &RTransaction<'a>, hierarchy: &mut HashMap<String, Ancestry>, root: &Ancestry, paths: &HashSet<String>) -> Result<(), PVCSError>{

            Ok(())
        }

        for path in paths {
            let mut path_hierarchy = vec![];
            let mut path_buf = PathBuf::from(path);
            path_hierarchy.push(path_buf.clone());
            while path_buf.pop() {
                path_hierarchy.push(path_buf.clone());
            }
            path_hierarchy.reverse();


        }


        // get relevant child

        // walk back down hierarchy

        // get relevant child, etc.,
        
        

        Ok(hierarchy)
    }
}


