use native_db::Database;

use crate::{db::{split_path, vc::{winfile::{WinFile, WinFileDirectory, WinFileEntry}, winfilestat::WinFileStat, workingwinfile::{WorkingWinFile, WorkingWinFileKey}}}, dbfs::windows::{fileattributes::FileAttributes, requestertoken::RequesterToken, securitydescriptor::SecurityDescriptor}, vcerror::VCError};

pub fn set_file_attributes(db: &Database, file_name: String, file_attributes: u32) -> Result<(), VCError> {
    let r = db.r_transaction()?;
    if let Some(win_file) = r.get().secondary::<WorkingWinFile>(WorkingWinFileKey::get_secondary_key_full, file_name)? {

        let mut win_file_new = win_file.clone();
        win_file_new.0.stat.attributes = FileAttributes::new(file_attributes);

        let rw = db.rw_transaction()?;
        rw.update( win_file, win_file_new)?;
        rw.commit()?;
    }
    
    Ok(())
}
