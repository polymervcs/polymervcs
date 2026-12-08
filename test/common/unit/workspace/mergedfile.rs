use rstest::rstest;

use super::*;

#[rstest]
#[case::the_folder_itself("a", "a", true)]
#[case::a_file_in_it("a/b.txt", "a", true)]
#[case::deeper("a/b/c.txt", "a", true)]
#[case::a_name_starting_with_it("a2", "a", false)]
#[case::in_a_folder_starting_with_it("a2/b.txt", "a", false)]
#[case::a_folder_it_is_in("a", "a/b", false)]
#[case::a_sibling("a/c", "a/b", false)]
// Paths in the workspace can come with "\" on Windows, so it counts as a separator everywhere
#[case::under_it_with_a_backslash("a\\b.txt", "a", true)]
#[case::deeper_with_a_backslash("a/b\\c.txt", "a/b", true)]
fn is_at_or_under_checks_whole_names(#[case] path: &str, #[case] folder: &str, #[case] expected: bool) {
    assert_eq!(is_at_or_under(path, folder), expected);
}
