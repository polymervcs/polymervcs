use chrono::{DateTime, Utc};
use native_db::{transaction::RwTransaction, Database};

use crate::{db::{get_committed_from_file_name, get_working_from_file_name, vc::{manytomany::workingancestries::{WorkingAncestries, WorkingAncestriesId, WorkingAncestriesKey}, winfile::WinFileEntry, workingwinfile::WorkingWinFile}}, vcerror::VCError};

pub fn clean_up(db: &Database, file_name: String, delete: bool) -> Result<(), VCError> {
    if !delete { return Ok(()) }

    let now = Utc::now();
    let rw = db.rw_transaction()?;
    if let Some((working, working_ancestry)) = get_working_from_file_name(db, &file_name[..])? {
        update_working_ancestry(&rw, &working, &working_ancestry, now)?;
    } else if let Some((committed, ancestry)) = get_committed_from_file_name(db, &file_name[..])? {
        
    }
    rw.commit()?;

    Ok(())
}

fn update_working_ancestry(rw: &RwTransaction, working: &WorkingWinFile, working_ancestry: &WorkingAncestries, now: DateTime<Utc>) -> Result<(), VCError> {
    match &working.entry.0 {
        WinFileEntry::File(_) => {
            rw.remove(working_ancestry)?;
            rw.remove(working)?;
            Ok(())
        },
        WinFileEntry::Directory => {

            Ok(())
        },
    }    
}