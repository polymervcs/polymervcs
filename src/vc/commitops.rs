use serde::{Deserialize, Serialize};

use crate::db::vc::{blob::BlobId, winfile::WinFileId};

#[derive(Serialize, Deserialize, PartialEq, Debug)]
pub enum CommitOp {
    AddFile {
        file_id: WinFileId,
    },
    Change {

    },
    Delete {
        file_id: WinFileId, 
    },
    Move {

    },
}
