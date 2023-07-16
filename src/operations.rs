use std::time::Instant;

use uuid::Uuid;

pub enum ChangeSetOperationTarget {
    File,
}

pub enum ChangeSetOperation {
    Add,
    Update{ prevFilePath: String, newFilePath: Option<String>,  },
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