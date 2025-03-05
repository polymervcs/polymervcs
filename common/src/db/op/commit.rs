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
    pub branch_id: BranchId,
    pub parent: Option<Parent>,
    pub merge: Option<CommitId>,
    pub root_file_id: FileId,
    pub new_blobs: HashSet<Blob>,
    pub new_ancestries: Vec<Ancestry>,
    pub new_files: Vec<CommittedFile>,
}

impl CommitArgs {
    pub async fn from_multipart(multipart: &mut Multipart) -> Result<CommitArgs, PVCSError> {
        let mut builder = CommitArgsBuilder::default();
        let mut new_blobs = HashSet::new();
        let mut new_ancestries = vec![];
        let mut new_files = vec![];
        
        while let Some(field) = multipart.next_field().await? {
            let name = field.name().unwrap();
            match name {
                "message" => {
                    let message = field.text().await?;
                    builder = builder.message(message);
                },
                "user_id" => {
                    let user_id = serde_json::from_str(&field.text().await?)?;
                    builder = builder.user_id(user_id);
                },
                "creation_time" => {
                    let creation_time = serde_json::from_str(&field.text().await?)?;
                    builder = builder.creation_time(creation_time);
                },
                "branch_id" => {
                    let branch_id = serde_json::from_str(&field.text().await?)?;
                    builder = builder.branch_id(branch_id);
                },
                "parent" => {
                    let parent = serde_json::from_str(&field.text().await?)?;
                    builder = builder.parent(parent);
                },
                "merge" => {
                    let merge = serde_json::from_str(&field.text().await?)?;
                    builder = builder.merge(merge);
                },
                "root_file_id" => {
                    let root_file_id = serde_json::from_str(&field.text().await?)?;
                    builder = builder.root_file_id(root_file_id);
                }
                "new_blobs" => {
                    let new_blob = serde_json::from_str(&field.text().await?)?;
                    new_blobs.insert(new_blob);
                }
                "new_ancestries" => {
                    let new_ancestry = serde_json::from_str(&field.text().await?)?;
                    new_ancestries.push(new_ancestry);
                },
                "new_files" => {
                    let new_file = serde_json::from_str(&field.text().await?)?;
                    new_files.push(new_file);
                },
                _ => {}
            };
        };
        
        builder = builder.new_ancestries(new_ancestries);
        builder = builder.new_blobs(new_blobs);
        builder = builder.new_files(new_files);

        Ok(builder.build()?)
    }

    pub fn to_form(&self) -> Form {
        let mut form = Form::new()
            .part("message", Part::text(self.message.clone()))
            .part("user_id", Part::text(serde_json::to_string(&self.user_id).unwrap()))
            .part("creation_time", Part::text(serde_json::to_string(&self.creation_time).unwrap()))
            .part("branch_id", Part::text(serde_json::to_string(&self.branch_id).unwrap()))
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