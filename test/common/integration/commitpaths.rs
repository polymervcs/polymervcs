//! Which paths a commit may have: `FilePath::check_path`, which the server runs on each commit it's sent and clients
//! run on what they sync. Every client writes a commit's paths under its workspace folder, so a path that some system
//! would write outside that folder, or into its `.pvcs` folder, would let one commit overwrite other users' files or
//! their workspace database, and one Windows can't write would stop Windows clients syncing it. It checks each name
//! with `paths::component`, whose own tests (`validation.rs`) cover which names those are; these cover
//! whole paths.

use std::path::{Component, Path};

use common::db::filepath::FilePath;
use proptest::prelude::*;
use rstest::rstest;

/// Why `path` is refused: the message after what every refusal starts with.
fn reason(path: &str) -> String {
    let message = FilePath::check_path(path).expect_err("refused").to_string();
    let start = format!("The path {path:?} can't be committed: ");
    message.strip_prefix(&start).unwrap_or_else(|| panic!("{message:?} doesn't start with {start:?}")).to_string()
}

#[rstest]
#[case::root("")]
#[case::a_file("a.txt")]
#[case::nested("a/b/c.txt")]
#[case::hidden(".hidden")]
#[case::ignore_rules("dir/.pvcsignore")]
#[case::spaces_inside(" a b")]
#[case::dots_inside("a..b")]
#[case::dots_first("...a")]
#[case::non_ascii("日本/ファイル.txt")]
#[case::pvcs_in_a_longer_name(".pvcs2/x")]
#[case::pvcs_without_its_dot("pvcs/x")]
#[case::pvcs_as_an_extension("a.pvcs")]
#[case::git(".git/config")]
fn a_path_every_system_writes_in_the_workspace_is_accepted(#[case] path: &str) {
    if let Err(err) = FilePath::check_path(path) {
        panic!("{path:?} refused: {err}");
    }
}

const EMPTY: &str = "is empty: a path can't start or end with `/`, or have two together";
const RELATIVE: &str = "names the folder it's in, or the one above it";
const SEPARATOR: &str = r"has a `/` or `\`, which separate folders";
const DRIVE: &str = "starts with a drive on Windows";
const DEVICE: &str = "is a device on Windows";
const WINDOWS: &str = r#"can't be written on Windows, which refuses names ending in a dot or space, or with control characters or any of <>:"|?*"#;
const PVCS: &str = "names the workspace's `.pvcs` folder on some systems";
const PVCS_IGNORE: &str = "is `.pvcsignore` spelled another way: only `.pvcsignore` holds ignore rules, and some systems would write one over the other";

/// Paths that would be written outside the workspace, into its `.pvcs` folder, or not at all on Windows, each refused
/// for its first bad name.
#[rstest]
#[case::leading_slash("/etc/passwd", "", EMPTY)]
#[case::only_a_slash("/", "", EMPTY)]
#[case::trailing_slash("a/", "", EMPTY)]
#[case::double_slash("a//b", "", EMPTY)]
#[case::dot(".", ".", RELATIVE)]
#[case::dot_dot_first("../outside.txt", "..", RELATIVE)]
#[case::dot_dot_inside("a/../../outside.txt", "..", RELATIVE)]
#[case::dot_inside("a/./b", ".", RELATIVE)]
#[case::dot_dot_space("a/.. /x", ".. ", WINDOWS)]
#[case::backslash_dot_dot("a\\..\\..\\x", "a\\..\\..\\x", SEPARATOR)]
#[case::backslash_in_a_folder("a/b\\c/d", "b\\c", SEPARATOR)]
#[case::drive("C:/Windows/x", "C:", DRIVE)]
#[case::data_stream("a.txt:stream", "a.txt:stream", WINDOWS)]
#[case::device("a/CON/x", "CON", DEVICE)]
#[case::question_mark("a?.txt", "a?.txt", WINDOWS)]
#[case::trailing_dot("notes.", "notes.", WINDOWS)]
#[case::the_workspace_database(".pvcs/workspace.db", ".pvcs", PVCS)]
#[case::in_a_folder("a/.pvcs/x", ".pvcs", PVCS)]
#[case::upper_case(".PVCS/workspace.db", ".PVCS", PVCS)]
#[case::trailing_dot_on_pvcs(".pvcs./x", ".pvcs.", PVCS)]
#[case::folder_stream(".pvcs::$INDEX_ALLOCATION/x", ".pvcs::$INDEX_ALLOCATION", PVCS)]
#[case::hfs_ignorable(".pv\u{200C}cs/x", ".pv\u{200C}cs", PVCS)]
#[case::short_name("PVCS~1/x", "PVCS~1", PVCS)]
#[case::ignore_rules_in_another_case("a/.PVCSIGNORE", ".PVCSIGNORE", PVCS_IGNORE)]
#[case::a_folder_named_like_ignore_rules(".PvcsIgnore/x", ".PvcsIgnore", PVCS_IGNORE)]
#[case::first_bad_name_only("a/../.pvcs", "..", RELATIVE)]
fn a_path_some_system_writes_elsewhere_or_not_at_all_is_refused(#[case] path: &str, #[case] name: &str, #[case] why: &str) {
    assert_eq!(reason(path), format!("{name:?} {why}"));
}

#[test]
fn the_message_names_the_path_the_name_and_why() {
    let err = FilePath::check_path("a/../../outside.txt").expect_err("refused");
    assert_eq!(err.to_string(), r#"The path "a/../../outside.txt" can't be committed: ".." names the folder it's in, or the one above it"#);
}

/// The names Windows sees in `path`: it splits at `\` as well as `/`, and drops each name's trailing dots and spaces.
fn windows_names(path: &str) -> Vec<String> {
    path.split(['/', '\\']).map(|name| name.trim_end_matches(['.', ' ']).to_string()).collect()
}

proptest! {
    /// Whatever is accepted is, on this system and on Windows, only names: no root, drive, `.` or `..`, and no
    /// `.pvcs` in any case, so it stays in the workspace and out of its `.pvcs` folder. And Windows writes it as it is.
    #[test]
    fn an_accepted_path_is_only_names_on_every_system(path in prop_oneof![
        // Most of these have a `\` or `:`, so names without them are tried more often
        3 => prop::collection::vec("[a. ~1PVCSpvcs\u{200C}?]{0,6}", 1..4).prop_map(|names| names.join("/")),
        1 => "[a./\\\\: ~1PVCSpvcs\u{200C}?]{0,12}",
    ]) {
        if path.is_empty() || FilePath::check_path(&path).is_err() { return Ok(()); }
        for component in Path::new(&path).components() {
            let Component::Normal(name) = component else {
                return Err(TestCaseError::fail(format!("{path:?} has {component:?}")));
            };
            prop_assert!(!name.eq_ignore_ascii_case(".pvcs"), "{:?} has {:?}", path, name);
        }
        prop_assert!(!path.contains([':', '?']), "{:?} has a character Windows refuses", path);
        for (name, windows_name) in path.split('/').zip(windows_names(&path)) {
            prop_assert_eq!(name, windows_name.as_str(), "{:?} has a name Windows changes", path);
            prop_assert!(!name.eq_ignore_ascii_case(".pvcs") && !name.eq_ignore_ascii_case("pvcs~1"), "{:?} has {:?} on Windows", path, name);
            // HFS+ leaves the character out only when comparing names
            prop_assert!(!name.replace('\u{200C}', "").eq_ignore_ascii_case(".pvcs"), "{:?} has {:?} on HFS+", path, name);
        }
    }

    /// Names of letters, digits, `_`, `-`, and dots and spaces inside them, are accepted at any depth, unless one is a
    /// Windows device name.
    #[test]
    fn a_path_of_ordinary_names_is_accepted(names in prop::collection::vec("[a-zA-Z0-9_-]([a-zA-Z0-9_. -]{0,6}[a-zA-Z0-9_-])?", 1..5)) {
        prop_assume!(!names.iter().any(|name| common::paths::component_is_windows_device(name)));
        let path = names.join("/");
        prop_assert!(FilePath::check_path(&path).is_ok(), "{:?} refused", path);
    }
}
