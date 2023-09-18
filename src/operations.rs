use std::time::Instant;

use uuid::Uuid;

pub enum ChangeSetOperationTarget {
    File,
}

pub enum ChangeSetOperation {
    Add,
    Update{ prev_file_path: String, new_file_path: Option<String>,  },
    Delete,
}

pub struct Branch {
    id: Uuid,
    time: Instant,
    user: Uuid,
    comment: String,
    changesets: Vec<ChangeSet>,
}

pub struct ChangeSet {
    id: Uuid,
    time: Instant,
    user: Uuid,
    comment: String,
    branch: Uuid,
    operations: Vec<ChangeSetOperation>,
}