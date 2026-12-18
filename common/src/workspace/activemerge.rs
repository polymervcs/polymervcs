// toasty generates a `from_commit_id(&self)` accessor for each `#[shared(from_commit_id)]` field
#![allow(clippy::wrong_self_convention)]

use serde::{Deserialize, Serialize};

use crate::{db::{commit::CommitId, op::merge::{MergeConflict, MergeFile}}, workspace::mergedfile::MergedFile};

#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, toasty::Embed)]
pub enum ActiveMerge {
    ResolvingMerge {
        #[shared(from_commit_id)]
        from_commit_id: CommitId,

        #[column(type = jsonb)]
        conflicts: toasty::Json<Vec<MergeConflict>>,

        #[serde(default)]
        #[column(type = jsonb)]
        clean_files: toasty::Json<Vec<MergeFile>>,

        #[serde(default)]
        #[shared(merged_files)]
        #[column(type = jsonb)]
        merged_files: toasty::Json<Vec<MergedFile>>,
    },
    MergeReady {
        #[shared(from_commit_id)]
        from_commit_id: CommitId,

        #[serde(default)]
        #[shared(merged_files)]
        #[column(type = jsonb)]
        merged_files: toasty::Json<Vec<MergedFile>>,
    },
}

impl ActiveMerge {
    #[must_use]
    pub fn from_commit_id(&self) -> &CommitId {
        match self {
            ActiveMerge::ResolvingMerge { from_commit_id, .. } => from_commit_id,
            ActiveMerge::MergeReady { from_commit_id, .. } => from_commit_id,
        }
    }

    #[must_use]
    pub fn merged_files(&self) -> &[MergedFile] {
        match self {
            ActiveMerge::ResolvingMerge { merged_files, .. } | ActiveMerge::MergeReady { merged_files, .. } => merged_files,
        }
    }
}
