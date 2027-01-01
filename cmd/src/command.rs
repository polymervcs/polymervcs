use clap::{ArgGroup, Parser, Subcommand};

use crate::find::FindArgs;

const AFTER_HELP: &str = "\
Environment variables:
  PVCS_TOKEN  A service token to use instead of signing in, such as in CI";

#[derive(Parser)]
#[command(name = "pvcs", version, about, long_about = None, after_help = AFTER_HELP)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Option<Command>,
}

#[derive(Subcommand)]
pub enum Command {
    /// Create a new branch from the workspace's current branch or commit
    Branch {
        /// Name of the new branch
        name: String,
    },
    /// Commit the workspace's pending changes
    Commit {
        /// Commit message
        message: String,
    },
    /// Create a new workspace in the current directory
    CreateWorkspace {
        /// URL of the PolymerVCS server
        server_url: String,
        /// Name of the new workspace
        name: String,
    },
    /// Delete a branch
    DeleteBranch {
        /// Full name of the branch to delete
        branch_name: String,
    },
    /// List branches or commits
    Find(FindArgs),
    /// Lock files so only you can commit changes to them
    Lock {
        /// Files to lock, relative to the current directory
        #[arg(required = true)]
        paths: Vec<String>,
    },
    /// List file locks
    Locks {
        /// Include Retained locks, not just active ones
        #[arg(long)]
        all: bool,
        /// Only show your own locks
        #[arg(long)]
        mine: bool,
    },
    /// Merge another branch into the workspace
    MergeFromBranch {
        /// Full name of the branch to merge from
        branch_name: String,
    },
    /// Resolve conflicts in the active merge
    MergeResolve,
    /// Rescan the workspace for added, changed and deleted files
    RefreshPending,
    /// Rename a branch
    RenameBranch {
        /// Full name of the branch to rename
        branch_name: String,
        /// New name for the branch
        new_name: String,
    },
    /// Rename the workspace
    ///
    /// Only changes what the workspace is called. Its folder keeps its name, and
    /// its file locks stay locked.
    RenameWorkspace {
        /// New name for the workspace
        new_name: String,
    },
    /// Sign in to a PolymerVCS server
    ///
    /// Asks for the server URL, email and password, except any already set in
    /// PVCS_SERVER_URL, PVCS_EMAIL and PVCS_PASSWORD. When stdin isn't a terminal,
    /// the ones still needed are read from its lines in that order.
    Signin,
    /// Sign out of the workspace's server
    Signout,
    /// Show the workspace's name, current branch and changes
    Status,
    /// Switch the workspace to another branch or commit
    #[command(group = ArgGroup::new("to").args(["branch_name", "commit"]).required(true))]
    Switch {
        /// Full name of the branch to switch to, at its latest commit
        branch_name: Option<String>,
        /// ID of the commit to switch to, instead of a branch
        #[arg(long, value_name = "COMMIT_ID")]
        commit: Option<u64>,
    },
    /// Release your locks on files
    ///
    /// A released lock whose changes are already committed stays Retained until
    /// that commit is merged into the lock's destination branch. Use --remove to
    /// delete the lock outright.
    Unlock {
        /// Files to unlock, relative to the current directory
        #[arg(required = true)]
        paths: Vec<String>,
        /// Delete the lock entirely, even where a commit retains it. Cannot be undone
        #[arg(long)]
        remove: bool,
    },
    /// Check whether a newer version of pvcs is available
    Update,
}
