use std::{ffi::OsString, path::Path};

use super::*;

const SWITCH: &str = if cfg!(windows) { "/" } else { "-" };

fn os(arg: &str) -> OsString {
    OsString::from(arg)
}

// Each side in its own temp folder, as `client::merge` does, under a home folder with a space in it
fn files() -> MergeToolFiles<'static> {
    MergeToolFiles {
        workspace: Path::new("/home/me/tmp/pvcs-merge-x/workspace/a b.txt"),
        workspace_title: "dir/a b.txt (workspace, main)",
        ancestor: Path::new("/home/me/tmp/pvcs-merge-x/ancestor/a b.txt"),
        ancestor_title: "dir/a b.txt (ancestor)",
        incoming: Path::new("/home/me/tmp/pvcs-merge-x/incoming/a b.txt"),
        incoming_title: "dir/a b.txt (incoming, main/feature)",
        merged: Path::new("/home/me/tmp/pvcs-merge-x/merged/a b.txt"),
    }
}

// Incoming on the left, the workspace in the middle, then the ancestor and the output
#[test]
fn beyond_compare_gets_incoming_workspace_ancestor_then_merged() {
    assert_eq!(beyond_compare_args(&files()), [
        os(&format!("{SWITCH}title1=dir/a b.txt (incoming, main/feature)")),
        os(&format!("{SWITCH}title2=dir/a b.txt (workspace, main)")),
        os(&format!("{SWITCH}title3=dir/a b.txt (ancestor)")),
        os("/home/me/tmp/pvcs-merge-x/incoming/a b.txt"),
        os("/home/me/tmp/pvcs-merge-x/workspace/a b.txt"),
        os("/home/me/tmp/pvcs-merge-x/ancestor/a b.txt"),
        os("/home/me/tmp/pvcs-merge-x/merged/a b.txt"),
    ]);
}

// The workspace on the left, the ancestor in the middle and incoming on the right, with the labels in the same order
#[test]
fn meld_auto_merges_workspace_ancestor_incoming_into_merged() {
    assert_eq!(meld_args(&files()), [
        os("--auto-merge"),
        os("--label"),
        os("dir/a b.txt (workspace, main)"),
        os("--label"),
        os("dir/a b.txt (ancestor)"),
        os("--label"),
        os("dir/a b.txt (incoming, main/feature)"),
        os("--output"),
        os("/home/me/tmp/pvcs-merge-x/merged/a b.txt"),
        os("/home/me/tmp/pvcs-merge-x/workspace/a b.txt"),
        os("/home/me/tmp/pvcs-merge-x/ancestor/a b.txt"),
        os("/home/me/tmp/pvcs-merge-x/incoming/a b.txt"),
    ]);
}

#[test]
fn titles_are_passed_as_they_are() {
    let files = MergeToolFiles { workspace_title: "\"quoted\" =$MERGED", ancestor_title: "", ..files() };
    assert_eq!(beyond_compare_args(&files)[1..3], [os(&format!("{SWITCH}title2=\"quoted\" =$MERGED")), os(&format!("{SWITCH}title3="))]);
    assert_eq!(meld_args(&files)[2..5], [os("\"quoted\" =$MERGED"), os("--label"), os("")]);
}

#[cfg(unix)]
#[test]
fn paths_that_arent_utf8_are_passed_unchanged() {
    use std::{ffi::OsStr, os::unix::ffi::OsStrExt};

    let [workspace, ancestor, incoming, merged] = [b"/w/\xff", b"/a/\xfe", b"/i/\xfd", b"/m/\xfc"].map(|bytes| Path::new(OsStr::from_bytes(bytes)));
    let files = MergeToolFiles { workspace, ancestor, incoming, merged, ..files() };
    let expected = [incoming, workspace, ancestor, merged].map(Path::as_os_str);
    assert_eq!(beyond_compare_args(&files)[3..], expected);
    assert_eq!(meld_args(&files)[8], merged.as_os_str());
    assert_eq!(meld_args(&files)[9..], [workspace, ancestor, incoming].map(Path::as_os_str));
}

#[cfg(windows)]
#[test]
fn beyond_compare_uses_slash_switches_on_windows() {
    assert_eq!(beyond_compare_args(&files())[..3], [
        os("/title1=dir/a b.txt (incoming, main/feature)"),
        os("/title2=dir/a b.txt (workspace, main)"),
        os("/title3=dir/a b.txt (ancestor)"),
    ]);
}
