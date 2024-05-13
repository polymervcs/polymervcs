use native_db::{db_type::{DatabaseSecondaryKeyOptions, KeyDefinition}, transaction::RTransaction, Input};

use crate::vcerror::VCError;

use self::{vc::iswinfile::IsWinFile, windows::winfile::WinFileEntry};

pub mod windows;
pub mod vc;

pub fn split_path<'a>(file_name: &'a String) -> Option<(&str, &str)> {
    
    let index = match file_name.rfind('\\') {
        Some(index) => index,
        None => return None,
    };

    Some(file_name.split_at(index + 1))
}

pub fn children<T: Input + IsWinFile<U>, U, K: KeyDefinition<DatabaseSecondaryKeyOptions>>(r: &RTransaction, file: &T, key_def: K, file_name: &str) -> Result<Vec<T>, VCError> {
    let vec = r.scan().secondary::<T>(key_def)?
        .start_with(&file.win_file().hierarchy[..])
        .filter(|w| w.win_file().hierarchy == file_name)
        .collect::<Vec<_>>();
    Ok(vec)  
}

pub fn has_children<T: Input + IsWinFile<U>, U, K: KeyDefinition<DatabaseSecondaryKeyOptions>>(r: &RTransaction, file: &T, key_def: K, file_name: &str) -> Result<bool, VCError> {
    let hierarchy = &file.win_file().hierarchy[..];
    let has_children = r.scan().secondary::<T>(key_def)?
        .start_with(&hierarchy[..])
        .filter(|w| w.win_file().hierarchy.len() != hierarchy.len())
        .peekable()
        .peek()
        .is_some();
    Ok(has_children)
}
