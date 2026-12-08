use rstest::rstest;

use super::*;

#[rstest]
#[case::the_branch_itself("main", "main", true)]
#[case::a_child("main/feature", "main", true)]
#[case::a_grandchild("main/feature/fix", "main", true)]
#[case::a_name_starting_with_it("main2", "main", false)]
#[case::a_child_of_a_name_starting_with_it("main2/feature", "main", false)]
#[case::a_parent("main", "main/feature", false)]
#[case::a_sibling("main/other", "main/feature", false)]
#[case::case_matters("Main/feature", "main", false)]
// Branch names only use "/"
#[case::backslash_is_part_of_a_name("main\\feature", "main", false)]
fn is_at_or_under_checks_whole_branch_names(#[case] full_branch_name: &str, #[case] destination: &str, #[case] expected: bool) {
    assert_eq!(is_at_or_under(full_branch_name, destination), expected);
}
