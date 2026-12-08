//! `Ignore` with `.pvcsignore` files on disk.

use std::path::PathBuf;

use common::workspace::ignore::{Case, Ignore, PVCS_IGNORE_FILE};
use rstest::rstest;
use tempfile::TempDir;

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
    assert_eq!(Ignore::with_case(&dir, Case::Sensitive).is_ignored(path, is_dir), ignored_if_sensitive, "Sensitive");
    assert_eq!(Ignore::with_case(&dir, Case::Fold).is_ignored(path, is_dir), ignored_if_fold, "Fold");
    Ok(())
}

#[test]
fn new_matches_case_the_way_the_platform_usually_does() -> Result<(), anyhow::Error> {
    let (_temp_dir, dir) = workspace_with_ignore_file("*.png\n")?;
    let folds_case = cfg!(any(windows, target_os = "macos"));
    assert_eq!(Ignore::new(&dir).is_ignored("a.PNG", false), folds_case);
    assert!(Ignore::new(&dir).is_ignored("a.png", false));
    Ok(())
}
