use std::{ffi::OsString, path::Path};

use super::*;

const SWITCH: &str = if cfg!(windows) { "/" } else { "-" };

fn files<'a>(old: &'a Path, new: &'a Path) -> DiffToolFiles<'a> {
    DiffToolFiles { old, old_title: "a b.txt (committed, main)", new, new_title: "a b.txt (workspace)" }
}

fn os(arg: &str) -> OsString {
    OsString::from(arg)
}

#[test]
fn beyond_compare_gets_both_titles_then_the_old_and_new_files() {
    let old = Path::new("/tmp/pvcs-diff-x/old/a b.txt");
    let new = Path::new("/home/me/My Workspace/a b.txt");
    assert_eq!(beyond_compare_args(&files(old, new)), [
        os(&format!("{SWITCH}title1=a b.txt (committed, main)")),
        os(&format!("{SWITCH}title2=a b.txt (workspace)")),
        os("/tmp/pvcs-diff-x/old/a b.txt"),
        os("/home/me/My Workspace/a b.txt"),
    ]);
}

#[test]
fn meld_gets_a_label_for_each_file_then_the_old_and_new_files() {
    let old = Path::new("/tmp/pvcs-diff-x/old/a b.txt");
    let new = Path::new("/home/me/My Workspace/a b.txt");
    assert_eq!(meld_args(&files(old, new)), [
        os("--label"),
        os("a b.txt (committed, main)"),
        os("--label"),
        os("a b.txt (workspace)"),
        os("/tmp/pvcs-diff-x/old/a b.txt"),
        os("/home/me/My Workspace/a b.txt"),
    ]);
}

#[test]
fn titles_are_passed_as_they_are() {
    let files = DiffToolFiles { old: Path::new("old"), old_title: "\"quoted\" =$OLD", new: Path::new("new"), new_title: "" };
    assert_eq!(beyond_compare_args(&files)[..2], [os(&format!("{SWITCH}title1=\"quoted\" =$OLD")), os(&format!("{SWITCH}title2="))]);
    assert_eq!(meld_args(&files)[..4], [os("--label"), os("\"quoted\" =$OLD"), os("--label"), os("")]);
}

#[cfg(unix)]
#[test]
fn paths_that_arent_utf8_are_passed_unchanged() {
    use std::os::unix::ffi::OsStrExt;

    let old = Path::new(std::ffi::OsStr::from_bytes(b"/tmp/old/\xff.txt"));
    let new = Path::new(std::ffi::OsStr::from_bytes(b"/ws/\xfe.txt"));
    let files = files(old, new);
    assert_eq!(beyond_compare_args(&files)[2..], [old.as_os_str(), new.as_os_str()]);
    assert_eq!(meld_args(&files)[4..], [old.as_os_str(), new.as_os_str()]);
}

#[cfg(windows)]
#[test]
fn beyond_compare_uses_slash_switches_on_windows() {
    let files = files(Path::new("C:\\Temp\\old\\a.txt"), Path::new("C:\\ws\\a.txt"));
    assert_eq!(beyond_compare_args(&files)[..2], [os("/title1=a b.txt (committed, main)"), os("/title2=a b.txt (workspace)")]);
}
