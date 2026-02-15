use native_db::{Key, ToKey, transaction::RTransaction};
use serde::{Deserialize, Serialize};

use crate::{db::{committedfile::CommittedFile, file::{FileEntry, FileId}, manytomany::ancestry::{Ancestry, AncestryKey}}, pvcserror::PVCSError};

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone)]
pub enum DiffType {
    Add,
    Changed(FileId),
    Renamed(FileId),
    RenamedAndChanged(FileId),
    Delete(FileId),
}

impl ToKey for DiffType {
    fn to_key(&self) -> native_db::Key {
        Key::new(postcard::to_stdvec(self).unwrap())
    }

    fn key_names() -> Vec<String> {
        vec!["DiffType".to_string()]
    }
}

pub async fn find_diffs<'a>(db_r: &RTransaction<'a>, from: &CommittedFile, to: &CommittedFile) -> Result<(), PVCSError> {

    match (&from.entry, &to.entry)  {
        (FileEntry::Directory, FileEntry::Directory) => {
            let from_files = get_comitted_files_in_dir(db_r, &from.file_id)?;
            let to_files   = get_comitted_files_in_dir(db_r, &to.file_id)?;

        },
        (FileEntry::File(from_blob_ids), FileEntry::File(to_blob_ids)) => todo!(),
        (FileEntry::File(blob_ids), FileEntry::Directory) => todo!(),
        (FileEntry::Directory, FileEntry::File(blob_ids)) => todo!(),
    }

    Ok(())
}

fn get_comitted_files_in_dir(db_r: &RTransaction, dir_file_id: &FileId) -> Result<Vec<Ancestry>, PVCSError> {
    Ok(db_r.scan().secondary::<Ancestry>(AncestryKey::parent_file_id)?
        .start_with(dir_file_id)?
        .filter_map(|x| x.ok())
        .collect())
}
