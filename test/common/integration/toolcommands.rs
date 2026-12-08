//! Custom diff and merge tool commands that are refused before anything runs: ones that can't be split into arguments,
//! and ones with no program in them.

use std::path::Path;

use common::localconfig::{
    difftool::{DiffTool, DiffToolFiles},
    mergetool::{MergeTool, MergeToolFiles},
};
use rstest::rstest;

fn open_diff_tool(exec: &str) -> Result<(), anyhow::Error> {
    let files = DiffToolFiles { old: Path::new("old.txt"), old_title: "old", new: Path::new("new.txt"), new_title: "new" };
    DiffTool::Custom { exec: exec.to_string() }.open(&files).map(|_| ())
}

async fn merge(exec: &str) -> Result<(), anyhow::Error> {
    let dir = tempfile::tempdir()?;
    let path = |name: &str| dir.path().join(name);
    for side in ["workspace", "ancestor", "incoming"] {
        std::fs::write(path(side), side)?;
    }
    let (workspace, ancestor, incoming, merged) = (path("workspace"), path("ancestor"), path("incoming"), path("merged"));
    let files = MergeToolFiles {
        workspace: &workspace,
        workspace_title: "workspace",
        ancestor: &ancestor,
        ancestor_title: "ancestor",
        incoming: &incoming,
        incoming_title: "incoming",
        merged: &merged,
    };
    MergeTool::Custom { exec: exec.to_string() }.merge(&files).await
}

#[rstest]
#[case::empty("")]
#[case::only_whitespace(" \t\n")]
#[cfg_attr(not(windows), case::only_a_comment("# meld \"$OLD\" \"$NEW\""))]
#[cfg_attr(windows, case::only_an_empty_argument("\"\""))]
#[tokio::test]
async fn a_command_without_a_program_is_refused(#[case] exec: &str) {
    let err = open_diff_tool(exec).unwrap_err();
    assert_eq!(err.to_string(), "The diff tool command is empty");
    let err = merge(exec).await.unwrap_err();
    assert_eq!(err.to_string(), "The merge tool command is empty");
}

#[cfg(not(windows))]
#[rstest]
#[case::an_unclosed_quote("meld \"$OLD")]
#[case::an_unclosed_single_quote("meld '$OLD")]
#[case::an_unclosed_quoted_program("\"/opt/My Tool/tool $OLD")]
#[case::a_trailing_backslash("tool C:\\Dir\\")]
#[tokio::test]
async fn a_command_that_cant_be_split_is_refused(#[case] exec: &str) {
    let err = open_diff_tool(exec).unwrap_err();
    assert_eq!(err.to_string(), format!("Couldn't parse the diff tool command {exec}"));
    let err = merge(exec).await.unwrap_err();
    assert_eq!(err.to_string(), format!("Couldn't parse the merge tool command {exec}"));
}
