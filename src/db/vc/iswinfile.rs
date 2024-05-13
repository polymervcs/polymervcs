use native_db::transaction::RTransaction;

use crate::{db::windows::winfile::WinFile, vcerror::VCError};

pub trait IsWinFile<T> {
    fn new(win_file: WinFile<T>) -> Self;
    fn win_file(&self) -> &WinFile<T>;
    fn win_file_mut(&mut self) -> &mut WinFile<T>;

    fn win_file_size(&self, r: &RTransaction) -> Result<(bool, usize), VCError>;
}