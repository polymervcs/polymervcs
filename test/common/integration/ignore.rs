//! `Ignore` with `.pvcsignore` files on disk.

use std::path::PathBuf;

use common::{
    paths::{RepoPath, component, workspace_repo_path},
    workspace::ignore::{Case, Ignore, PVCS_IGNORE_FILE},
};
use proptest::prelude::*;
use rstest::rstest;
use tempfile::TempDir;
use common::testing::rp;

// A workspace folder holding only a root .pvcsignore with `patterns`
fn workspace_with_ignore_file(patterns: &str) -> Result<(TempDir, PathBuf), anyhow::Error> {
    let temp_dir = TempDir::new()?;
    std::fs::write(temp_dir.path().join(PVCS_IGNORE_FILE), patterns)?;
    let dir = temp_dir.path().to_path_buf();
    Ok((temp_dir, dir))
}

const PATTERNS: &str = "*.png\n!Keep.png\nBuild/\n/Docs/notes.txt\n";

#[rstest]
#[case::bare_name_same_case("a.png", false, true, true)]
#[case::bare_name_other_case("a.PNG", false, false, true)]
#[case::bare_name_other_case_in_a_folder("art/A.Png", false, false, true)]
#[case::negated_same_case("Keep.png", false, false, false)]
#[case::negated_other_case("keep.png", false, true, false)]
#[case::folder_pattern_same_case("Build", true, true, true)]
#[case::folder_pattern_other_case("build", true, false, true)]
#[case::folder_pattern_on_a_file("build", false, false, false)]
#[case::in_a_folder_matched_in_other_case("src/BUILD/out.txt", false, false, true)]
#[case::anchored_same_case("Docs/notes.txt", false, true, true)]
#[case::anchored_other_case("docs/NOTES.txt", false, false, true)]
#[case::anchored_in_another_folder("sub/docs/notes.txt", false, false, false)]
#[case::pvcs_folder(".pvcs", true, true, true)]
fn patterns_match_by_the_case_mode_given(
    #[case] path: &str,
    #[case] is_dir: bool,
    #[case] ignored_if_sensitive: bool,
    #[case] ignored_if_fold: bool,
) -> Result<(), anyhow::Error> {
    let (_temp_dir, dir) = workspace_with_ignore_file(PATTERNS)?;
    assert_eq!(Ignore::with_case(&dir, Case::Sensitive).is_ignored(&rp(path), is_dir), ignored_if_sensitive, "Sensitive");
    assert_eq!(Ignore::with_case(&dir, Case::Fold).is_ignored(&rp(path), is_dir), ignored_if_fold, "Fold");
    Ok(())
}

#[test]
fn new_matches_case_the_way_the_platform_usually_does() -> Result<(), anyhow::Error> {
    let (_temp_dir, dir) = workspace_with_ignore_file("*.png\n")?;
    let folds_case = cfg!(any(windows, target_os = "macos"));
    assert_eq!(Ignore::new(&dir).is_ignored(&rp("a.PNG"), false), folds_case);
    assert!(Ignore::new(&dir).is_ignored(&rp("a.png"), false));
    Ok(())
}

/// A temporary workspace folder holding `entries`: a path ending in `/` is a folder, any other a file holding the text
/// given with it. Parent folders are implied.
fn workspace(entries: &[(&str, &str)]) -> Result<TempDir, anyhow::Error> {
    let dir = TempDir::new()?;
    for (path, contents) in entries {
        match path.strip_suffix('/') {
            Some(folder) => std::fs::create_dir_all(dir.path().join(folder))?,
            None => {
                let path = dir.path().join(path);
                std::fs::create_dir_all(path.parent().unwrap())?;
                std::fs::write(path, contents)?;
            },
        }
    }
    Ok(dir)
}

/// Whether `path` is ignored in `dir`, checking that both case modes agree, as they should for paths in the same case
/// as the patterns.
fn ignored(dir: &TempDir, path: &str, is_dir: bool) -> bool {
    ignored_names(dir, &rp(path), is_dir)
}

/// [`ignored`] for a path given as its names.
fn ignored_names(dir: &TempDir, path: &RepoPath, is_dir: bool) -> bool {
    let sensitive = Ignore::with_case(dir.path(), Case::Sensitive).is_ignored(path, is_dir);
    let fold = Ignore::with_case(dir.path(), Case::Fold).is_ignored(path, is_dir);
    assert_eq!(sensitive, fold, "{path:?}: the case modes disagree");
    sensitive
}

/// The names [`workspace_repo_path`] splits `relative`, a path in `dir` written as this system writes paths, into.
fn names_on_disk(dir: &TempDir, relative: &str) -> Result<RepoPath, anyhow::Error> {
    let workspace_dir = dir.path().to_path_buf();
    workspace_repo_path(&workspace_dir, &workspace_dir.join(relative))
}

/// A `.pvcsignore`'s patterns apply to everything under its folder; a deeper one's take precedence over a shallower
/// one's, and in one file later patterns over earlier ones.
#[rstest]
#[case::root_pattern("debug.log", false, true)]
#[case::root_negation("keep.log", false, false)]
#[case::root_pattern_in_a_folder("c/debug.log", false, true)]
#[case::root_negation_in_a_folder("c/keep.log", false, false)]
#[case::root_tmp("x.tmp", false, true)]
#[case::deeper_file_ignores_what_the_root_negated("a/keep.log", false, true)]
#[case::deeper_file_negates_what_the_root_ignored("a/x.tmp", false, false)]
#[case::root_pattern_under_a_deeper_file("a/debug.log", false, true)]
#[case::deepest_file_negates_again("a/b/keep.log", false, false)]
#[case::middle_file_applies_under_it("a/b/x.tmp", false, false)]
#[case::root_pattern_under_two_files("a/b/debug.log", false, true)]
#[case::in_one_file_later_wins("ab.txt", false, true)]
#[case::in_one_file_a_later_negation_wins("a.txt", false, false)]
#[case::in_one_file_only_its_pattern("x.txt", false, true)]
fn deeper_files_and_later_patterns_take_precedence(#[case] path: &str, #[case] is_dir: bool, #[case] expected: bool) -> Result<(), anyhow::Error> {
    let dir = workspace(&[
        (PVCS_IGNORE_FILE, "*.log\n!keep.log\n*.tmp\n*.txt\n!a*.txt\nab.txt\n"),
        ("a/.pvcsignore", "keep.log\n!*.tmp\n"),
        ("a/b/.pvcsignore", "!keep.log\n"),
    ])?;
    assert_eq!(ignored(&dir, path, is_dir), expected);
    Ok(())
}

/// `build/` only matches folders, at any depth. A pattern with a `/` at its start or in its middle is anchored to the
/// folder of its `.pvcsignore`; `*` doesn't match a `/`, but `**/` does.
#[rstest]
#[case::folder_pattern_on_a_folder("build", true, true)]
#[case::folder_pattern_on_a_file("build", false, false)]
#[case::folder_pattern_deeper("a/b/build", true, true)]
#[case::in_a_folder_it_matches("a/build/x.o", false, true)]
#[case::deeper_in_a_folder_it_matches("a/build/sub/x.o", false, true)]
#[case::a_file_named_like_it_in_a_folder("a/build.o", false, false)]
#[case::anchored_at_the_root("top.txt", false, true)]
#[case::anchored_at_the_root_not_deeper("a/top.txt", false, false)]
#[case::anchored_in_a_folder("a/out", false, true)]
#[case::anchored_in_a_folder_not_deeper("a/b/out", false, false)]
#[case::anchored_in_a_folder_not_at_the_root("out", false, false)]
#[case::slash_inside_anchors("a/sub/gen.rs", false, true)]
#[case::slash_inside_anchors_not_deeper("a/x/sub/gen.rs", false, false)]
#[case::star_in_its_folder("docs/a.md", false, true)]
#[case::star_not_across_folders("docs/sub/a.md", false, false)]
#[case::double_star_at_the_root("gen/a.rs", false, true)]
#[case::double_star_deeper("x/y/gen/a.rs", false, true)]
#[case::double_star_then_star_not_across_folders("gen/sub/a.rs", false, false)]
fn folder_patterns_anchors_and_stars(#[case] path: &str, #[case] is_dir: bool, #[case] expected: bool) -> Result<(), anyhow::Error> {
    let dir = workspace(&[
        (PVCS_IGNORE_FILE, "build/\n/top.txt\ndocs/*.md\n**/gen/*.rs\n"),
        ("a/.pvcsignore", "/out\nsub/gen.rs\n"),
    ])?;
    assert_eq!(ignored(&dir, path, is_dir), expected);
    Ok(())
}

/// Nothing under an ignored folder can be re-included, by a later negation or by a `.pvcsignore` inside it. The folder's
/// own name can be, by a later negation of it.
#[test]
fn nothing_under_an_ignored_folder_is_re_included() -> Result<(), anyhow::Error> {
    let dir = workspace(&[
        (PVCS_IGNORE_FILE, "build/\n!build/keep.txt\n!keep.txt\nout/\n!a/out/\n"),
        ("build/.pvcsignore", "!*\n"),
    ])?;
    for path in ["build/keep.txt", "build/sub/keep.txt", "build/.pvcsignore"] {
        assert!(ignored(&dir, path, false), "{path:?}");
        let mut ignore = Ignore::with_case(dir.path(), Case::Sensitive);
        assert!(ignore.in_ignored_folder(&rp(path)), "{path:?}");
        // Its own name isn't ignored, only the folder it's in
        assert!(!ignore.matches(&rp(path), false), "{path:?}");
    }
    let mut ignore = Ignore::with_case(dir.path(), Case::Sensitive);
    assert!(!ignore.in_ignored_folder(&rp("build")));
    assert!(ignore.is_ignored(&rp("build"), true));
    // A folder negated after a folder pattern isn't ignored, and neither is what's in it
    assert!(ignored(&dir, "b/out/x.txt", false));
    assert!(!ignored(&dir, "a/out", true));
    assert!(!ignored(&dir, "a/out/x.txt", false));
    Ok(())
}

/// Like `.gitignore` files: blank lines and lines starting with `#` are skipped (`\#` is a `#`), spaces at the end of
/// a pattern are dropped, Windows line endings work, and a byte order mark at the start is skipped.
#[rstest]
#[case::commented_out("a.txt", false)]
#[case::trailing_spaces_dropped("a.log", true)]
#[case::escaped_hash("#notes", true)]
#[case::after_a_blank_line("a.tmp", true)]
#[case::first_line_after_the_byte_order_mark("a.bak", true)]
fn comments_blank_lines_line_endings_and_byte_order_marks(#[case] path: &str, #[case] expected: bool) -> Result<(), anyhow::Error> {
    let dir = workspace(&[(PVCS_IGNORE_FILE, "\u{feff}*.bak\r\n# *.txt\r\n*.log  \r\n\\#notes\r\n\r\n*.tmp")])?;
    assert_eq!(ignored(&dir, path, false), expected);
    Ok(())
}

/// Only a file named exactly `.pvcsignore` holds a folder's rules, on every system. Where file systems ignore case,
/// opening `.pvcsignore` opens a `.PVCSIGNORE` too, which used to be read there and not elsewhere.
#[rstest]
#[case::upper_case(".PVCSIGNORE")]
#[case::mixed_case(".PvcsIgnore")]
#[case::longer_name(".pvcsignore.txt")]
#[case::without_its_dot("pvcsignore")]
fn only_a_file_named_exactly_pvcsignore_holds_rules(#[case] name: &str) -> Result<(), anyhow::Error> {
    let dir = workspace(&[(name, "*.txt\n"), (&format!("a/{name}"), "*.txt\n")])?;
    for path in ["x.txt", "a/x.txt"] {
        assert!(!ignored(&dir, path, false), "{path:?}");
        assert!(!Ignore::new(dir.path()).is_ignored(&rp(path), false), "{path:?}");
    }
    Ok(())
}

#[test]
fn a_file_named_pvcsignore_holds_rules() -> Result<(), anyhow::Error> {
    let dir = workspace(&[(PVCS_IGNORE_FILE, "*.txt\n"), ("a/.pvcsignore", "*.log\n")])?;
    assert!(Ignore::new(dir.path()).is_ignored(&rp("x.txt"), false));
    assert!(Ignore::new(dir.path()).is_ignored(&rp("a/x.log"), false));
    Ok(())
}

/// Where file systems tell case apart, a folder can hold both: only `.pvcsignore` counts.
#[cfg(target_os = "linux")]
#[test]
fn beside_a_pvcsignore_another_case_is_not_read() -> Result<(), anyhow::Error> {
    let dir = workspace(&[(PVCS_IGNORE_FILE, "*.txt\n"), (".PVCSIGNORE", "*.log\n")])?;
    // A temporary folder that ignores case has written both to one file
    if std::fs::read_dir(dir.path())?.count() != 2 {
        return Ok(());
    }
    assert!(ignored(&dir, "x.txt", false));
    assert!(!ignored(&dir, "x.log", false));
    Ok(())
}

/// Every name some system reads as the workspace's `.pvcs` folder, which no commit may have, is always ignored,
/// whether it's a file or a folder, in both case modes, with everything in it. So it never shows as pending, only for
/// the server to refuse the commit.
#[rstest]
#[case::exact(".pvcs")]
#[case::upper_case(".PVCS")]
#[case::mixed_case(".Pvcs")]
#[case::long_s(".pvc\u{17f}")]
#[case::trailing_dot(".pvcs.")]
#[case::trailing_space(".pvcs ")]
#[case::trailing_dots_and_spaces(".pvcs . .")]
#[case::short_name("PVCS~1")]
#[case::later_short_name("pvcs~12")]
#[case::data_stream(".pvcs::$INDEX_ALLOCATION")]
#[case::hfs_ignorable(".pv\u{200C}cs")]
#[case::byte_order_mark("\u{feff}.PVCS")]
fn a_name_some_system_reads_as_pvcs_is_always_ignored(#[case] name: &str) -> Result<(), anyhow::Error> {
    let dir = TempDir::new()?;
    for path in [name.to_string(), format!("a/{name}"), format!("a/b/{name}")] {
        for is_dir in [true, false] {
            assert!(ignored(&dir, &path, is_dir), "{path:?}, is_dir: {is_dir}");
            assert!(Ignore::with_case(dir.path(), Case::Sensitive).matches(&rp(&path), is_dir), "{path:?}, is_dir: {is_dir}");
        }
        assert!(ignored(&dir, &format!("{path}/x.txt"), false), "in {path:?}");
    }
    Ok(())
}

/// Even a `.pvcsignore` negating it doesn't re-include it.
#[test]
fn a_negated_pvcs_name_is_still_ignored() -> Result<(), anyhow::Error> {
    let dir = workspace(&[(PVCS_IGNORE_FILE, "!.PVCS\n!.pvcs\n!*\n")])?;
    assert!(ignored(&dir, ".PVCS", true));
    assert!(ignored(&dir, "a/.pvcs", false));
    Ok(())
}

#[rstest]
#[case::longer(".pvcs2")]
#[case::without_its_dot("pvcs")]
#[case::as_an_extension("a.pvcs")]
#[case::ignore_rules(".pvcsignore")]
#[case::more_after_a_space(".pvcs x")]
#[case::short_name_without_a_number("PVCS~")]
#[case::short_name_of_another_name("PVC~1")]
#[case::git(".git")]
fn a_name_like_pvcs_is_not_ignored(#[case] name: &str) -> Result<(), anyhow::Error> {
    let dir = TempDir::new()?;
    for path in [name.to_string(), format!("a/{name}")] {
        for is_dir in [true, false] {
            assert!(!ignored(&dir, &path, is_dir), "{path:?}, is_dir: {is_dir}");
        }
    }
    Ok(())
}

proptest! {
    /// With no patterns, what's ignored is exactly what a commit refuses as the `.pvcs` folder.
    #[test]
    fn with_no_patterns_only_what_a_commit_refuses_as_pvcs_is_ignored(name in prop_oneof![
        "[.pPvVcCsS~1 :x\u{200C}\u{17f}\u{feff}]{1,8}",
        // Close to `.pvcs` or its short name more often
        "[\u{feff}\u{200C}]?\\.[pP]\u{200C}?[vV][cC][sS\u{17f}][. x]{0,3}(:x)?",
        "[pP][vV][cC][sS]~[0-9x]{0,2}[. x]{0,2}",
    ], is_dir: bool) {
        prop_assume!(name != "." && name != "..");
        let dir = TempDir::new().unwrap();
        let refused_as_pvcs = component(&name) == Err(common::paths::component::Error::DotPvcsDir);
        prop_assert_eq!(Ignore::with_case(dir.path(), Case::Sensitive).is_ignored(&rp(&name), is_dir), refused_as_pvcs, "Sensitive");
        prop_assert_eq!(Ignore::with_case(dir.path(), Case::Fold).is_ignored(&rp(&name), is_dir), refused_as_pvcs, "Fold");
    }
}

/// Like git, a `.pvcsignore` that's a symbolic link isn't followed, and one that can't be read, or is a folder, has
/// no patterns.
#[cfg(unix)]
#[rstest]
#[case::to_a_file("rules.txt")]
#[case::to_nothing("missing.txt")]
fn a_pvcsignore_that_is_a_link_has_no_patterns(#[case] target: &str) -> Result<(), anyhow::Error> {
    let dir = workspace(&[("rules.txt", "*.txt\n")])?;
    std::os::unix::fs::symlink(target, dir.path().join(PVCS_IGNORE_FILE))?;
    assert!(!ignored(&dir, "x.txt", false));
    assert!(!ignored(&dir, "a/x.txt", false));
    Ok(())
}

#[cfg(unix)]
#[test]
fn a_pvcsignore_that_cannot_be_read_has_no_patterns() -> Result<(), anyhow::Error> {
    use std::os::unix::fs::PermissionsExt;

    let dir = workspace(&[(PVCS_IGNORE_FILE, "*.txt\n")])?;
    let path = dir.path().join(PVCS_IGNORE_FILE);
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o000))?;
    // A user who can read it anyway (root) can't check this
    if std::fs::read(&path).is_ok() { return Ok(()); }
    assert!(!ignored(&dir, "x.txt", false));
    Ok(())
}

#[test]
fn a_pvcsignore_that_is_a_folder_has_no_patterns() -> Result<(), anyhow::Error> {
    let dir = workspace(&[(".pvcsignore/x.txt", "*.txt\n"), ("a/.pvcsignore/", "")])?;
    assert!(!ignored(&dir, "x.txt", false));
    assert!(!ignored(&dir, "a/x.txt", false));
    Ok(())
}

/// Each folder's rules are read when first needed and kept, so one `Ignore` gives the same answers while files change
/// (callers that delete a `.pvcsignore` rely on this). A new `Ignore` reads them again.
#[test]
fn rules_are_read_once() -> Result<(), anyhow::Error> {
    let dir = workspace(&[(PVCS_IGNORE_FILE, "*.txt\n"), ("a/", "")])?;
    let mut ignore = Ignore::with_case(dir.path(), Case::Sensitive);
    assert!(ignore.is_ignored(&rp("a/x.txt"), false));
    std::fs::write(dir.path().join(PVCS_IGNORE_FILE), "*.log\n")?;
    std::fs::write(dir.path().join("a/.pvcsignore"), "!x.txt\n")?;
    assert!(ignore.is_ignored(&rp("a/x.txt"), false));
    assert!(!ignore.is_ignored(&rp("a/x.log"), false));
    let mut ignore = Ignore::with_case(dir.path(), Case::Sensitive);
    assert!(!ignore.is_ignored(&rp("a/x.txt"), false));
    assert!(ignore.is_ignored(&rp("a/x.log"), false));
    Ok(())
}

/// A deeper `.pvcsignore`'s patterns match in the case mode given too.
#[rstest]
#[case::sensitive(Case::Sensitive, false)]
#[case::fold(Case::Fold, true)]
fn deeper_patterns_match_by_the_case_mode_given(#[case] case: Case, #[case] expected: bool) -> Result<(), anyhow::Error> {
    let dir = workspace(&[("a/.pvcsignore", "*.TMP\n/Out/\n")])?;
    let mut ignore = Ignore::with_case(dir.path(), case);
    assert_eq!(ignore.is_ignored(&rp("a/x.tmp"), false), expected);
    assert_eq!(ignore.is_ignored(&rp("a/out"), true), expected);
    assert_eq!(ignore.is_ignored(&rp("a/out/x.txt"), false), expected);
    assert!(!ignore.is_ignored(&rp("a/b/out"), true));
    Ok(())
}

/// On Windows a path on disk can have `\` between its names. `Ignore` takes names, so it's [`workspace_repo_path`] that
/// splits a path there, and the rules then apply as they would to the same path written with `/`.
#[cfg(windows)]
#[test]
fn backslashes_separate_names_on_windows() -> Result<(), anyhow::Error> {
    let dir = workspace(&[(PVCS_IGNORE_FILE, "build/\n"), ("a/b/.pvcsignore", "*.log\n")])?;
    assert_eq!(names_on_disk(&dir, "a\\b\\x.log")?, rp("a/b/x.log"));
    assert!(ignored_names(&dir, &names_on_disk(&dir, "a\\b\\x.log")?, false));
    assert!(ignored_names(&dir, &names_on_disk(&dir, "a\\build\\x.txt")?, false));
    assert!(ignored_names(&dir, &names_on_disk(&dir, "a\\.PVCS\\x.txt")?, false));
    assert!(!ignored_names(&dir, &names_on_disk(&dir, "a\\x.log")?, false));
    Ok(())
}

/// Elsewhere `\` is part of a name, so [`workspace_repo_path`] keeps `a\x.log` as a file at the root, not in a folder
/// `a`.
#[cfg(not(windows))]
#[test]
fn backslashes_are_part_of_a_name_elsewhere() -> Result<(), anyhow::Error> {
    let dir = workspace(&[("a/.pvcsignore", "*.log\n")])?;
    assert_eq!(names_on_disk(&dir, "a\\x.log")?, RepoPath::new(vec!["a\\x.log".to_owned()]));
    assert!(!ignored_names(&dir, &names_on_disk(&dir, "a\\x.log")?, false));
    assert!(!ignored_names(&dir, &names_on_disk(&dir, "a\\.PVCS\\x.txt")?, false));
    std::fs::write(dir.path().join(PVCS_IGNORE_FILE), "*.log\n")?;
    assert!(ignored_names(&dir, &names_on_disk(&dir, "a\\x.log")?, false));
    Ok(())
}
