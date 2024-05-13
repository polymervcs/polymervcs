use native_db::Database;

use crate::{db::vc::{iswinfile::IsWinFile, workingwinfile::{WorkingWinFile, WorkingWinFileKey}}, dbfs::windows::fileattributes::FileAttributes, vcerror::VCError};

pub fn set_file_attributes(db: &Database, file_name: String, file_attributes: u32) -> Result<(), VCError> {
    let r = db.r_transaction()?;
    if let Some(working) = r.get().secondary::<WorkingWinFile>(WorkingWinFileKey::get_secondary_key_full, file_name)? {

        let mut working_new = working.clone();
        working_new.win_file_mut().stat.attributes = FileAttributes::new(file_attributes);

        let rw = db.rw_transaction()?;
        rw.update( working, working_new)?;
        rw.commit()?;
    }
    
    Ok(())
}
