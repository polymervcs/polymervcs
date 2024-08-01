use chrono::{DateTime, Utc};
use native_db::transaction::RwTransaction;

use crate::{db::file::FileId, pvcserror::PVCSError, workspace::{manytomany::workingancestries::{WorkingAncestries, WorkingAncestriesId}, workspace::{Workspace, WorkspaceId}}};

pub fn reset_working_ancestries(rw: &RwTransaction, now: DateTime<Utc>) -> Result<FileId, PVCSError> {
    let working_ancestries = rw.scan().primary::<WorkingAncestries>()?.all().collect::<Vec<_>>();
    for working_ancestry in working_ancestries {
        rw.remove(working_ancestry.unwrap())?;
    }

    let root_file_id = FileId::new(now);

    rw.insert( WorkingAncestries {
        working_ancestries_id: WorkingAncestriesId::new(now),
        parent_file_id: None,
        path: "\\".to_owned(),
        file_id: root_file_id,
        last_write_time: now,       
    })?;

    Ok(root_file_id)
}
