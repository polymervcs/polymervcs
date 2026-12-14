//! Which lock rule, if any, applies to a file on a branch. `LockRuleMatcher::new` compiles the rules (in the order
//! they were made), `for_branch` keeps the ones that apply to a branch, and `destination` gives the branch a file's lock
//! goes to, or `None` when it doesn't lock.

use common::db::{branch::BranchId, lockrule::{LockRuleDestination, LockRuleDetails, LockRuleId}, lockrulematcher::LockRuleMatcher};
use proptest::prelude::*;
use rstest::rstest;
use uuid::Uuid;
use common::testing::rp;

/// A rule, as the server stores it. Branch IDs come from the names, so tests only need the names.
fn rule(pattern: &str, destinations: &[&str], excluded_branches: &[&str]) -> LockRuleDetails {
    LockRuleDetails {
        lock_rule_id: LockRuleId(Uuid::nil()),
        destinations: destinations.iter().map(|name| destination(name)).collect(),
        excluded_branches: excluded_branches.iter().map(|branch| branch.to_string()).collect(),
        pattern: pattern.to_string(),
    }
}

fn destination(full_branch_name: &str) -> LockRuleDestination {
    // FNV-1a, so different names get different IDs
    let id = full_branch_name.bytes().fold(0x6c62272e07bb014262b821756295c58d_u128, |hash, byte| (hash ^ byte as u128).wrapping_mul(0x0000000001000000000000000000013B));
    LockRuleDestination { branch_id: BranchId(Uuid::from_u128(id)), full_branch_name: full_branch_name.to_string() }
}

/// The destination branch a file on `branch` locks to, by name.
fn locks_to(rules: &[LockRuleDetails], branch: &str, path: &str) -> Option<String> {
    let matcher = LockRuleMatcher::new(rules.to_vec());
    let destination = matcher.for_branch(branch).destination(&rp(path)).cloned();
    if let Some(destination) = &destination {
        assert_eq!(destination, &self::destination(&destination.full_branch_name), "the destination keeps its branch ID");
    }
    destination.map(|destination| destination.full_branch_name)
}

/// Whether one rule for `main` locks a file on `main`.
fn locks(pattern: &str, path: &str) -> bool {
    locks_to(&[rule(pattern, &["main"], &[])], "main", path).is_some()
}

#[rstest]
// A name without a / matches at any depth, and so does everything inside a folder it matches
#[case::a_file_type_at_the_root("*.png", "a.png", true)]
#[case::a_file_type_in_a_folder("*.png", "art/concepts/a.png", true)]
#[case::another_file_type("*.png", "a.psd", false)]
#[case::a_file_type_followed_by_more("*.png", "a.png.bak", false)]
#[case::a_file_type_as_a_folder_name("*.png", "a.png/b.txt", true)]
#[case::a_package_folder("*.logicx", "Song.logicx", true)]
#[case::a_file_inside_a_package_folder("*.logicx", "music/Song.logicx/Alternatives/000/ProjectData", true)]
#[case::a_bare_name_as_a_file("Library", "Library", true)]
#[case::a_bare_name_as_a_deep_folder("Library", "a/b/Library/c.prefs", true)]
#[case::a_bare_name_is_the_whole_name("Library", "MyLibrary/c.prefs", false)]
#[case::one_character("?.txt", "a.txt", true)]
#[case::one_character_not_two("?.txt", "ab.txt", false)]
#[case::a_group("*.{png,psd}", "a/b.psd", true)]
#[case::a_group_not_matching("*.{png,psd}", "a/b.tif", false)]
#[case::a_class("[a-c]*.txt", "b1.txt", true)]
#[case::a_class_not_matching("[a-c]*.txt", "d1.txt", false)]
#[case::a_star_alone_matches_any_name("*", "a/b/c", true)]
#[case::two_stars_alone_match_any_file("**", "a/b/c", true)]
// A pattern with a / in it starts at the workspace root
#[case::an_anchored_file("art/*.png", "art/a.png", true)]
#[case::an_anchored_file_in_another_folder("art/*.png", "old/art/a.png", false)]
#[case::star_doesnt_cross_a_slash("art/*.png", "art/concepts/a.png", false)]
#[case::star_matches_a_folder_and_so_what_it_holds("art/*", "art/concepts/a.png", true)]
#[case::two_stars_cross_slashes("art/**/*.png", "art/concepts/old/a.png", true)]
#[case::two_stars_match_no_folders("art/**/*.png", "art/a.png", true)]
#[case::everything_under_a_folder("art/**", "art/concepts/a.png", true)]
#[case::everything_under_a_folder_but_not_itself("art/**", "art", false)]
#[case::leading_two_stars_match_the_root("**/Library/*.prefs", "Library/a.prefs", true)]
#[case::leading_two_stars_match_any_depth("**/Library/*.prefs", "a/b/Library/a.prefs", true)]
#[case::leading_two_stars_then_star_doesnt_cross_a_slash("**/Library/*.prefs", "a/Library/sub/a.prefs", false)]
#[case::a_leading_slash_is_trimmed("/root.txt", "root.txt", true)]
#[case::a_leading_slash_anchors("/root.txt", "a/root.txt", false)]
#[case::a_leading_slash_with_a_folder("/art/a.png", "art/a.png", true)]
// A pattern ending in / only matches folders, at any depth without another / and from the root with one
#[case::a_folder_holds_its_files("art/", "art/a.png", true)]
#[case::a_folder_holds_deep_files("art/", "art/concepts/old/a.png", true)]
#[case::a_folder_at_any_depth("art/", "games/art/a.png", true)]
#[case::a_folder_isnt_a_file("art/", "art", false)]
#[case::a_folder_isnt_a_file_in_a_folder("art/", "games/art", false)]
#[case::a_folder_is_the_whole_name("art/", "artwork/a.png", false)]
#[case::a_folder_type("*.logicx/", "Song.logicx/ProjectData", true)]
#[case::a_folder_type_isnt_a_file("*.logicx/", "Song.logicx", false)]
#[case::an_anchored_folder("/art/", "art/a.png", true)]
#[case::an_anchored_folder_isnt_at_any_depth("/art/", "games/art/a.png", false)]
#[case::an_anchored_folder_isnt_a_file("/art/", "art", false)]
#[case::a_folder_path("art/concepts/", "art/concepts/a.png", true)]
#[case::a_folder_path_starts_at_the_root("art/concepts/", "games/art/concepts/a.png", false)]
#[case::a_folder_path_isnt_a_file("art/concepts/", "art/concepts", false)]
// Matching ignores case, in the pattern and the path
#[case::an_uppercase_path("*.png", "Art/A.PNG", true)]
#[case::an_uppercase_pattern("ART/*.PNG", "art/a.png", true)]
#[case::an_uppercase_folder("art/", "ART/a.png", true)]
// Only ASCII letters, as in ignore rules
#[case::non_ascii_letters_keep_their_case("É*.txt", "éa.txt", false)]
#[case::non_ascii_letters_in_the_same_case("É*.txt", "Éa.txt", true)]
#[case::a_class_ignores_case("[a-c].txt", "B.txt", true)]
// Matched as text, with no special meaning
#[case::spaces("My Project/*.png", "My Project/a.png", true)]
#[case::a_backslash_isnt_an_escape("a\\*.png", "a\\b.png", true)]
fn a_pattern_matches_files(#[case] pattern: &str, #[case] path: &str, #[case] expected: bool) {
    assert_eq!(locks(pattern, path), expected, "{pattern:?} on {path:?}");
}

#[rstest]
#[case::matching("!*.png", "a.png")]
#[case::matching_a_folder("!art/", "art/a.png")]
#[case::not_matching("!*.png", "a.psd")]
fn a_never_lock_rule_alone_locks_nothing(#[case] pattern: &str, #[case] path: &str) {
    assert!(!locks(pattern, path));
}

#[rstest]
#[case::a_file_left_to_the_first_rule("b.png", Some("main"))]
#[case::a_file_both_match("art/a.png", None)]
#[case::a_file_neither_matches("art/a.psd", None)]
fn a_later_never_lock_rule_wins(#[case] path: &str, #[case] expected: Option<&str>) {
    let rules = [rule("*.png", &["main"], &[]), rule("!art/*.png", &["main"], &[])];
    assert_eq!(locks_to(&rules, "main", path).as_deref(), expected);
}

#[rstest]
#[case::a_file_left_to_the_first_rule("b.png", None)]
#[case::a_file_both_match("art/a.png", Some("main"))]
fn a_later_lock_rule_wins_over_never_lock(#[case] path: &str, #[case] expected: Option<&str>) {
    let rules = [rule("!*.png", &["main"], &[]), rule("art/", &["main"], &[])];
    assert_eq!(locks_to(&rules, "main", path).as_deref(), expected);
}

#[test]
fn a_never_lock_folder_covers_what_it_holds() {
    let rules = [rule("*.png", &["main"], &[]), rule("!keep/", &["main"], &[])];
    assert_eq!(locks_to(&rules, "main", "keep/deep/a.png"), None);
    assert_eq!(locks_to(&rules, "main", "a.png").as_deref(), Some("main"));
    assert_eq!(locks_to(&rules, "main", "keep.png").as_deref(), Some("main"));
}

#[rstest]
#[case::only_the_first_matches("b.png", Some("main"))]
#[case::only_the_second_matches("art/a.psd", Some("main/art"))]
#[case::both_match("art/a.png", Some("main/art"))]
fn the_last_matching_rule_picks_the_destination(#[case] path: &str, #[case] expected: Option<&str>) {
    let rules = [rule("*.png", &["main"], &[]), rule("art/", &["main/art"], &[])];
    assert_eq!(locks_to(&rules, "main/art/fix", path).as_deref(), expected);

    let reversed = [rules[1].clone(), rules[0].clone()];
    let expected_reversed = if path == "art/a.png" { Some("main") } else { expected };
    assert_eq!(locks_to(&reversed, "main/art/fix", path).as_deref(), expected_reversed);
}

/// A never-lock rule only applies on the branches it's for, like any other rule.
#[rstest]
#[case::where_only_the_lock_rule_applies("main", Some("main"))]
#[case::where_both_apply("main/art", None)]
#[case::under_where_both_apply("main/art/fix", None)]
#[case::where_the_never_lock_rule_is_excluded("main/art/keep", Some("main"))]
fn a_never_lock_rule_only_applies_on_its_branches(#[case] branch: &str, #[case] expected: Option<&str>) {
    let rules = [rule("*.png", &["main"], &[]), rule("!*.png", &["main/art"], &["main/art/keep"])];
    assert_eq!(locks_to(&rules, branch, "a.png").as_deref(), expected);
}

#[rstest]
#[case::a_matching_branch("main/experiments/a", "main/experiments/*", true)]
#[case::star_doesnt_cross_a_slash("main/experiments/a/b", "main/experiments/*", false)]
#[case::star_isnt_empty_after_a_slash("main/experiments", "main/experiments/*", false)]
#[case::a_star_in_the_middle("main/art-concepts/a", "*/art-concepts/*", true)]
#[case::a_star_in_the_middle_isnt_a_slash("main/x/art-concepts/a", "*/art-concepts/*", false)]
#[case::a_star_at_the_start_isnt_empty("art-concepts/a", "*/art-concepts/*", false)]
#[case::two_stars_cross_slashes("main/experiments/a/b", "main/experiments/**", true)]
#[case::a_full_name("main/experiment", "main/experiment", true)]
// Excluding a branch doesn't exclude the branches made from it
#[case::a_full_name_not_its_children("main/experiment/fix", "main/experiment", false)]
#[case::a_full_name_not_a_longer_name("main/experiment2", "main/experiment", false)]
// Branch names are matched as they are, unlike file paths
#[case::case_matters("main/Experiment", "main/experiment", false)]
#[case::a_class("main/exp1", "main/exp[0-9]", true)]
#[case::a_group("main/b", "main/{a,b}", true)]
fn excluded_branches(#[case] branch: &str, #[case] excluded_branch: &str, #[case] excluded: bool) {
    let rules = [rule("*.png", &["main", "art-concepts"], &[excluded_branch])];
    let matcher = LockRuleMatcher::new(rules.to_vec());
    assert_eq!(matcher.for_branch(branch).is_empty(), excluded);
    assert_eq!(locks_to(&rules, branch, "a.png").is_none(), excluded);
}

#[rstest]
#[case::the_first("main/a")]
#[case::the_second("main/b")]
fn any_excluded_branch_excludes(#[case] branch: &str) {
    let rules = [rule("*.png", &["main"], &["main/a", "main/b"])];
    assert_eq!(locks_to(&rules, branch, "a.png"), None);
    assert_eq!(locks_to(&rules, "main/c", "a.png").as_deref(), Some("main"));
}

#[rstest]
#[case::the_destination_itself("main", Some("main"))]
#[case::under_the_shorter_one("main/other", Some("main"))]
#[case::the_longer_one("main/feature", Some("main/feature"))]
#[case::under_the_longer_one("main/feature/fix", Some("main/feature"))]
#[case::a_name_starting_with_the_longer_one("main/feature2", Some("main"))]
#[case::a_name_starting_with_the_shorter_one("main2", None)]
#[case::under_a_name_starting_with_the_shorter_one("main2/feature", None)]
#[case::another_branch("dev", None)]
#[case::case_matters("Main", None)]
fn the_longest_destination_at_or_above_the_branch_wins(#[case] branch: &str, #[case] expected: Option<&str>) {
    for destinations in [["main", "main/feature"], ["main/feature", "main"]] {
        let rules = [rule("*.png", &destinations, &[])];
        let matcher = LockRuleMatcher::new(rules.to_vec());
        assert_eq!(matcher.for_branch(branch).is_empty(), expected.is_none(), "{branch} with {destinations:?}");
        assert_eq!(locks_to(&rules, branch, "a.png").as_deref(), expected, "{branch} with {destinations:?}");
    }
}

#[test]
fn each_rule_has_its_own_destination() {
    let rules = [rule("*.png", &["main"], &[]), rule("*.psd", &["main/art"], &[]), rule("*.wav", &["main/audio"], &[])];
    assert_eq!(locks_to(&rules, "main/art/fix", "a.png").as_deref(), Some("main"));
    assert_eq!(locks_to(&rules, "main/art/fix", "a.psd").as_deref(), Some("main/art"));
    assert_eq!(locks_to(&rules, "main/art/fix", "a.wav"), None);
}

#[test]
fn no_rules_lock_nothing() {
    let matcher = LockRuleMatcher::new(vec![]);
    assert!(matcher.for_branch("main").is_empty());
    assert_eq!(matcher.for_branch("main").destination(&rp("a.png")), None);
}

#[test]
fn a_rule_with_no_destinations_applies_nowhere() {
    let matcher = LockRuleMatcher::new(vec![rule("*.png", &[], &[])]);
    assert!(matcher.for_branch("main").is_empty());
}

#[test]
fn a_branch_with_rules_isnt_empty_even_if_nothing_locks() {
    let matcher = LockRuleMatcher::new(vec![rule("!*.png", &["main"], &[])]);
    assert!(!matcher.for_branch("main").is_empty());
}

/// The server checks rules before saving them, so one that doesn't compile is from an older version or was written to
/// the database some other way. It's skipped, so the rest still work.
#[rstest]
#[case::a_pattern("[", &[])]
#[case::an_unclosed_group("a{b", &[])]
#[case::a_never_lock_pattern("![", &[])]
#[case::an_excluded_branch("*.psd", &["main/["])]
#[case::one_of_several_excluded_branches("*.psd", &["main/a", "{"])]
fn a_rule_that_doesnt_compile_is_skipped(#[case] pattern: &str, #[case] excluded_branches: &[&str]) {
    let rules = [rule("*.png", &["main"], &[]), rule(pattern, &["main/art"], excluded_branches), rule("*.psd", &["main"], &[])];
    // Every path that rule might have matched behaves as if it weren't there
    for path in ["a.png", "a.psd", "[", "a{b", "art/a.png"] {
        let without = locks_to(&[rules[0].clone(), rules[2].clone()], "main/art", path);
        assert_eq!(locks_to(&rules, "main/art", path), without, "{path}");
    }
    assert_eq!(locks_to(&rules, "main/art", "a.png").as_deref(), Some("main"));
}

/// Patterns like the ones people write: names, which match at any depth, and paths, which start at the root.
const NAMES: &[&str] = &["*.png", "*.PSD", "art/", "*.logicx", "Library", "[a-c]*", "*.{png,psd}", "?", "sub", "**", "*"];
const PATHS: &[&str] = &["/art/", "Art/*.png", "**/Library/*.prefs", "art/**", "/root.txt", "art/sub/"];

/// Any of the patterns above, some never-lock.
fn patterns() -> impl Strategy<Value = String> {
    let pattern = prop::sample::select([NAMES, PATHS].concat());
    (any::<bool>(), pattern).prop_map(|(never, pattern)| if never { format!("!{pattern}") } else { pattern.to_string() })
}

/// Paths made of names the patterns above use, in any case.
fn paths() -> impl Strategy<Value = String> {
    let name = prop::sample::select(vec!["art", "ART", "sub", "Library", "a.png", "B.PNG", "x.prefs", "Song.logicx", "root.txt", "b", "c.psd", "Art"]);
    prop::collection::vec(name, 1..5).prop_map(|names| names.join("/"))
}

/// A rule for one of two destinations that both hold the branch `main/feature/fix`, so the result says which rule won.
fn one_rule() -> impl Strategy<Value = LockRuleDetails> {
    (patterns(), prop::sample::select(vec!["main", "main/feature"])).prop_map(|(pattern, destination)| rule(&pattern, &[destination], &[]))
}

const BRANCH: &str = "main/feature/fix";

/// `locks_to`, for many paths with one matcher, since compiling the rules takes most of the time.
fn locks_to_each(rules: &[LockRuleDetails], paths: &[String]) -> Vec<Option<String>> {
    let matcher = LockRuleMatcher::new(rules.to_vec());
    let rules = matcher.for_branch(BRANCH);
    paths.iter().map(|path| rules.destination(&rp(&path)).map(|destination| destination.full_branch_name.clone())).collect()
}

proptest! {
    /// Adding a rule at the end changes only the files it matches, and decides those.
    #[test]
    fn a_new_last_rule_decides_the_files_it_matches(rules in prop::collection::vec(one_rule(), 0..6), new_rule in one_rule(), paths in prop::collection::vec(paths(), 1..8)) {
        let is_never_lock = new_rule.pattern.starts_with('!');
        let lock_version = rule(new_rule.pattern.trim_start_matches('!'), &[&new_rule.destinations[0].full_branch_name], &[]);
        let mut with_it = rules.clone();
        with_it.push(new_rule);

        let before = locks_to_each(&rules, &paths);
        let after = locks_to_each(&with_it, &paths);
        let new_rule_alone = locks_to_each(&[lock_version], &paths);
        for (i, path) in paths.iter().enumerate() {
            let expected = match &new_rule_alone[i] {
                Some(_) if is_never_lock => None,
                Some(destination) => Some(destination.clone()),
                None => before[i].clone(),
            };
            prop_assert_eq!(&after[i], &expected, "{}", path);
        }
    }

    /// File paths are matched ignoring case.
    #[test]
    fn the_case_of_a_path_doesnt_matter(rules in prop::collection::vec(one_rule(), 0..6), paths in prop::collection::vec(paths(), 1..8)) {
        let lower = locks_to_each(&rules, &paths.iter().map(|path| path.to_lowercase()).collect::<Vec<_>>());
        prop_assert_eq!(&locks_to_each(&rules, &paths), &lower);
        prop_assert_eq!(&locks_to_each(&rules, &paths.iter().map(|path| path.to_uppercase()).collect::<Vec<_>>()), &lower);
    }

    /// A pattern without a / in the middle matches at any depth.
    #[test]
    fn a_name_matches_inside_any_folder(pattern in prop::sample::select(NAMES), folder in paths(), paths in prop::collection::vec(paths(), 1..8)) {
        let rules = [rule(pattern, &["main"], &[])];
        let deeper: Vec<String> = paths.iter().map(|path| format!("{folder}/{path}")).collect();
        for ((path, locked), locked_deeper) in paths.iter().zip(locks_to_each(&rules, &paths)).zip(locks_to_each(&rules, &deeper)) {
            if locked.is_some() {
                prop_assert!(locked_deeper.is_some(), "{} on {}/{}", pattern, folder, path);
            }
        }
    }
}
