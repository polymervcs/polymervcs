pub mod bearertoken;
pub mod branch;
pub mod commit;
pub mod diff;
pub mod findbranches;
pub mod findcommits;
pub mod findusers;
pub mod heartbeat;
pub mod lock;
pub mod merge;
pub mod mergeresolve;
pub mod refresh;
pub mod revision;
pub mod sessionstore;
pub mod signin;
pub mod signout;
pub mod switch;
pub mod syncdb;
pub(crate) mod transport;
pub mod workspace;

use std::collections::{HashMap, HashSet};

use dioxus::prelude::*;
use serde::{Deserialize, Serialize};

use crate::db::{branch::{Branch, BranchId}, commit::{Commit, CommitId}, onetomany::branchparents::Parent};

pub(crate) trait ServerErrorMessage: Sized {
    async fn error_for_status_with_message(self) -> Result<Self, anyhow::Error>;
}

impl ServerErrorMessage for reqwest::Response {
    async fn error_for_status_with_message(self) -> Result<Self, anyhow::Error> {
        let status = self.status();
        if !status.is_client_error() && !status.is_server_error() {
            return Ok(self);
        }

        #[derive(Deserialize)]
        struct ErrorBody {
            message: String,
        }

        let url = self.url().clone();
        match self.json::<ErrorBody>().await {
            Ok(body) => Err(anyhow::anyhow!(body.message)),
            Err(_) => Err(anyhow::anyhow!("HTTP status {status} for url ({url})")),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Store)]
pub struct CommitDisplayData {
    pub commit: Commit,
    pub branch: Branch,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Store)]
pub struct BranchDisplayData {
    pub branch: Branch,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BranchParentDisplayData {
    pub branch: Branch,
    pub parent_branch: Branch,
    pub parent: Parent,
}

#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize, Store)]
pub struct FindCommitsAndDisplayData {
    pub commits: Vec<CommitDisplayData>,
    pub branches: HashMap<BranchId, Branch>,
    pub branch_parents: HashMap<BranchId, BranchParentDisplayData>,
    pub branch_full_names: HashMap<BranchId, String>,
    pub lock_holder_commit_ids: HashSet<CommitId>,
}

impl FindCommitsAndDisplayData {
    #[must_use]
    pub fn deletable_commit_ids(&self) -> HashSet<CommitId> {
        let built_on = self.branch_parents.values()
            .filter_map(|branch_parent| match branch_parent.parent {
                Parent::Commit(commit_id) => Some(commit_id),
                Parent::Branch(_) => None,
            })
            .chain(self.commits.iter().filter_map(|cdd| cdd.commit.merge_from_commit_id))
            .collect::<HashSet<_>>();

        let parents_on_branch = self.commits.iter()
            .filter_map(|cdd| Some((cdd.branch.branch_id, cdd.commit.parent_commit_id?)))
            .collect::<HashSet<_>>();

        self.commits.iter()
            .filter(|cdd| !parents_on_branch.contains(&(cdd.branch.branch_id, cdd.commit.commit_id)))
            .map(|cdd| cdd.commit.commit_id)
            .filter(|commit_id| !built_on.contains(commit_id))
            .filter(|commit_id| !self.lock_holder_commit_ids.contains(commit_id))
            .collect()
    }
}

#[cfg(test)]
#[path = "../../../test/common/unit/client/mod.rs"]
mod tests;
