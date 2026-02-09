use std::collections::HashSet;

use axum::extract::Multipart;
use derive_builder::Builder;
use reqwest::multipart::{Form, Part};
use serde::{Deserialize, Serialize};

use crate::{db::{blob::Blob, branch::BranchId, commit::CommitId, committedfile::CommittedFile, datetime::DateTime, file::FileId, manytomany::ancestry::Ancestry, onetomany::branchparents::Parent, user::UserId}, pvcserror::PVCSError};

#[derive(Debug, Deserialize, Serialize, Builder)]
#[builder(pattern = "owned")]
pub struct CommitArgs {
    pub message: String,
    pub user_id: UserId,
    pub creation_time: DateTime,
    pub parent: Parent,
    pub merge: Option<CommitId>,
    pub root_file_id: FileId,
    pub new_blobs: HashSet<Blob>,
    pub new_ancestries: Vec<Ancestry>,
    pub new_files: Vec<CommittedFile>,
}

impl CommitArgs {
    pub fn to_form(&self) -> Form {
        let mut form = Form::new()
            .part("message", Part::text(self.message.clone()))
            .part("user_id", Part::text(serde_json::to_string(&self.user_id).unwrap()))
            .part("creation_time", Part::text(serde_json::to_string(&self.creation_time).unwrap()))
            .part("parent", Part::text(serde_json::to_string(&self.parent).unwrap()))
            .part("merge", Part::text(serde_json::to_string(&self.merge).unwrap()))
            .part("root_file_id", Part::text(serde_json::to_string(&self.root_file_id).unwrap()));

        for new_blob in &self.new_blobs {
            form = form.part("new_blobs", Part::text(serde_json::to_string(&new_blob).unwrap()));
        };

        for new_ancestry in &self.new_ancestries {
            form = form.part("new_ancestries", Part::text(serde_json::to_string(&new_ancestry).unwrap()));
        };

        for new_file in &self.new_files {
            form = form.part("new_files", Part::text(serde_json::to_string(&new_file).unwrap()));
        };

        form 
    }
}