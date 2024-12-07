use native_db::transaction::RwTransaction;

use crate::{db::{datetime::DateTime,file::FileId}, pvcserror::PVCSError, workspace::manytomany::workingancestries::{WorkingAncestries, WorkingAncestriesId}};

pub fn reset_working_ancestries(rw: &RwTransaction, now: &DateTime) -> Result<FileId, PVCSError> {
    for working_ancestry in rw.scan().primary::<WorkingAncestries>()?.all()?.filter_map(|w| w.ok()) {
        rw.remove(working_ancestry)?;
    }

    let root_file_id = FileId::new(now);

    rw.insert( WorkingAncestries {
        working_ancestries_id: WorkingAncestriesId::new(now),
        parent_file_id: None,
        path: "\\".to_owned(),
        file_id: root_file_id,
        last_write_time: now.clone(),       
    })?;

    Ok(root_file_id)
}
