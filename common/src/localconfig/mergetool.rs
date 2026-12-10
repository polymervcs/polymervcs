use std::{ffi::OsString, io::ErrorKind, path::Path, process::ExitStatus};

use anyhow::Context;
use serde::{Deserialize, Serialize};
use tokio::process::Command;

use super::command::{replace_placeholders, split_command};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Hash)]
pub enum MergeTool {
    BeyondCompare,
    Meld,
    Custom {
        exec: String,
    },
}

pub struct MergeToolFiles<'a> {
    pub workspace: &'a Path,
    pub workspace_title: &'a str,
    pub ancestor: &'a Path,
    pub ancestor_title: &'a str,
    pub incoming: &'a Path,
    pub incoming_title: &'a str,
    pub merged: &'a Path,
}

impl MergeTool {
    pub async fn merge(&self, files: &MergeToolFiles<'_>) -> Result<(), anyhow::Error> {
        tokio::fs::copy(files.workspace, files.merged).await?;
        let unsaved_modified = tokio::fs::metadata(files.merged).await?.modified()?;
        let unsaved_bytes = tokio::fs::read(files.merged).await?;

        let status = self.run(files).await?;

        // Some merge tools' exit codes describe the files rather than whether the merge worked (Beyond Compare's do), so only a saved result counts
        let saved = match tokio::fs::metadata(files.merged).await {
            Ok(metadata) => metadata.modified()? != unsaved_modified || tokio::fs::read(files.merged).await? != unsaved_bytes,
            Err(err) if err.kind() == ErrorKind::NotFound => false,
            Err(err) => return Err(err.into()),
        };
        if !saved {
            return Err(anyhow::anyhow!("The merge tool closed without saving ({})", status));
        }
        Ok(())
    }

    // Waits for the merge tool to be closed
    async fn run(&self, files: &MergeToolFiles<'_>) -> Result<ExitStatus, anyhow::Error> {
        match self {
            MergeTool::BeyondCompare => {
                let args = beyond_compare_args(files);
                // Like git's bc mergetool, bcomp is preferred since it waits for the merge where bcompare doesn't, but Linux only has bcompare
                match Command::new("bcomp").args(&args).status().await {
                    Err(err) if err.kind() == ErrorKind::NotFound => {
                        Command::new("bcompare").args(args).status().await.context("Couldn't run Beyond Compare (bcomp or bcompare)")
                    },
                    status => status.context("Couldn't run Beyond Compare (bcomp)"),
                }
            },
            // Meld waits for the merge's tab to be closed, even when it hands the merge to an already open window
            MergeTool::Meld => Command::new("meld").args(meld_args(files)).status().await.context("Couldn't run Meld (meld)"),
            MergeTool::Custom { exec } => {
                let Some(args) = split_command(exec) else {
                    return Err(anyhow::anyhow!("Couldn't parse the merge tool command {}", exec));
                };
                let [workspace, ancestor, incoming, merged] = [files.workspace, files.ancestor, files.incoming, files.merged].map(Path::to_string_lossy);
                let placeholders = [("$WORKSPACE", &*workspace), ("$ANCESTOR", &ancestor), ("$INCOMING", &incoming), ("$MERGED", &merged)];
                let mut args = replace_placeholders(args, &placeholders)?.into_iter();
                let Some(program) = args.next() else {
                    return Err(anyhow::anyhow!("The merge tool command is empty"));
                };
                Command::new(&program).args(args).status().await.with_context(|| format!("Couldn't run merge tool {}", program))
            },
        }
    }
}

fn beyond_compare_args(files: &MergeToolFiles) -> [OsString; 7] {
    let switch = if cfg!(windows) { "/" } else { "-" };
    [
        OsString::from(format!("{switch}title1={}", files.incoming_title)),
        OsString::from(format!("{switch}title2={}", files.workspace_title)),
        OsString::from(format!("{switch}title3={}", files.ancestor_title)),
        OsString::from(files.incoming),
        OsString::from(files.workspace),
        OsString::from(files.ancestor),
        OsString::from(files.merged),
    ]
}

fn meld_args(files: &MergeToolFiles) -> [OsString; 12] {
    [
        OsString::from("--auto-merge"),
        OsString::from("--label"),
        OsString::from(files.workspace_title),
        OsString::from("--label"),
        OsString::from(files.ancestor_title),
        OsString::from("--label"),
        OsString::from(files.incoming_title),
        OsString::from("--output"),
        OsString::from(files.merged),
        OsString::from(files.workspace),
        OsString::from(files.ancestor),
        OsString::from(files.incoming),
    ]
}

#[cfg(test)]
#[path = "../../../test/common/unit/localconfig/mergetool.rs"]
mod tests;
