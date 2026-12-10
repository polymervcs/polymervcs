use std::{ffi::OsString, io::ErrorKind, path::Path};

use anyhow::Context;
use serde::{Deserialize, Serialize};
use tokio::process::{Child, Command};

use super::command::{replace_placeholders, split_command};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Hash)]
pub enum DiffTool {
    BeyondCompare,
    Meld,
    Custom {
        exec: String,
    },
}

pub struct DiffToolFiles<'a> {
    pub old: &'a Path,
    pub old_title: &'a str,
    pub new: &'a Path,
    pub new_title: &'a str,
}

impl DiffTool {
    // Doesn't wait for the diff tool to be closed. Like the merge tool, its exit code describes the files rather than whether it worked, so
    // only failing to start it counts as an error.
    pub fn open(&self, files: &DiffToolFiles<'_>) -> Result<Child, anyhow::Error> {
        match self {
            DiffTool::BeyondCompare => {
                let args = beyond_compare_args(files);
                // See MergeTool::run
                match Command::new("bcomp").args(&args).spawn() {
                    Err(err) if err.kind() == ErrorKind::NotFound => {
                        Command::new("bcompare").args(args).spawn().context("Couldn't run Beyond Compare (bcomp or bcompare)")
                    },
                    child => child.context("Couldn't run Beyond Compare (bcomp)"),
                }
            },
            DiffTool::Meld => Command::new("meld").args(meld_args(files)).spawn().context("Couldn't run Meld (meld)"),
            DiffTool::Custom { exec } => {
                let Some(args) = split_command(exec) else {
                    return Err(anyhow::anyhow!("Couldn't parse the diff tool command {}", exec));
                };
                let (old, new) = (files.old.to_string_lossy(), files.new.to_string_lossy());
                let mut args = replace_placeholders(args, &[("$OLD", &old), ("$NEW", &new)])?.into_iter();
                let Some(program) = args.next() else {
                    return Err(anyhow::anyhow!("The diff tool command is empty"));
                };
                Command::new(&program).args(args).spawn().with_context(|| format!("Couldn't run diff tool {}", program))
            },
        }
    }
}

fn beyond_compare_args(files: &DiffToolFiles) -> [OsString; 4] {
    let switch = if cfg!(windows) { "/" } else { "-" };
    [
        OsString::from(format!("{switch}title1={}", files.old_title)),
        OsString::from(format!("{switch}title2={}", files.new_title)),
        OsString::from(files.old),
        OsString::from(files.new),
    ]
}

fn meld_args(files: &DiffToolFiles) -> [OsString; 6] {
    [
        OsString::from("--label"),
        OsString::from(files.old_title),
        OsString::from("--label"),
        OsString::from(files.new_title),
        OsString::from(files.old),
        OsString::from(files.new),
    ]
}

#[cfg(test)]
#[path = "../../../test/common/unit/localconfig/difftool.rs"]
mod tests;
