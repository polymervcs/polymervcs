//! Checking a lock rule's file pattern and excluded branches before it's saved. The lock rule form only runs
//! `LockRule::validate_pattern` and `LockRule::validate_excluded_branch` (it also runs in the browser, where the glob
//! library isn't available), so what they accept has to compile in `LockRuleMatcher` too, or the form takes a rule
//! that the server then refuses.

use common::db::lockrule::LockRule;
use rstest::rstest;

#[rstest]
#[case::a_file_type("*.png")]
#[case::a_file_in_any_library_folder("**/Library/*.prefs")]
#[case::a_package_folder("*.logicx")]
#[case::never_lock("!*.png")]
#[case::a_folder("art/")]
#[case::a_folder_by_its_full_path("/art/concepts/")]
#[case::a_file_at_the_root("/root.txt")]
#[case::everything("**")]
#[case::everything_under_a_folder("art/**")]
#[case::anything_but_one_character("?.txt")]
#[case::a_group("*.{png,psd}")]
#[case::an_empty_group_entry("a{,b}.txt")]
#[case::a_class("[a-z]*.txt")]
#[case::a_negated_class("[!a-c].txt")]
#[case::a_caret_negated_class("[^a-c].txt")]
#[case::a_closing_bracket_first_in_a_class("[]a].txt")]
#[case::a_closing_bracket_first_in_a_negated_class("[!]a].txt")]
#[case::a_hyphen_first_in_a_class("[-a].txt")]
#[case::a_hyphen_last_in_a_class("[a-].txt")]
#[case::a_range_of_one("[a-a].txt")]
#[case::a_range_ending_in_a_hyphen("[!--].txt")]
#[case::a_range_from_a_hyphen_first_in_a_class("[--0]")]
#[case::brackets_and_braces_in_a_class("[[{}].txt")]
#[case::a_brace_after_a_closing_bracket_first_in_a_class("[]}]{a,b}")]
#[case::an_opening_brace_after_a_closing_bracket_first_in_a_class("[]{]")]
#[case::a_group_holding_a_class_with_a_closing_brace("{a,[}]}")]
#[case::a_posix_class("[[:alpha:]]*.txt")]
#[case::a_posix_class_then_a_range("[[:digit:]-9].txt")]
#[case::an_unknown_posix_class_is_a_bracket_and_letters("[[:bogus:]]")]
#[case::a_comma_outside_a_group("a,b.txt")]
#[case::a_dot_in_a_name("a/.hidden/b..c")]
#[case::spaces("My Project/*.png")]
#[case::non_ascii("É/ñ*.txt")]
fn validate_pattern_accepts(#[case] pattern: &str) {
    assert_eq!(LockRule::validate_pattern(pattern), Ok(()));
}

#[rstest]
#[case::empty("", "Enter a file or folder pattern")]
#[case::only_slashes("///", "Enter a file or folder pattern")]
#[case::only_never_lock("!", "Enter a file or folder pattern")]
#[case::never_lock_and_a_slash("!/", "Enter a file or folder pattern")]
#[case::two_never_locks("!!*.png", "Use a single ! for files that should never lock")]
#[case::three_never_locks("!!!*.png", "Use a single ! for files that should never lock")]
#[case::a_tab("a\tb", "Patterns can't contain tabs or line breaks")]
#[case::a_line_break("*.png\n*.psd", "Patterns can't contain tabs or line breaks")]
#[case::a_carriage_return("*.png\r", "Patterns can't contain tabs or line breaks")]
#[case::a_null("a\0b", "Patterns can't contain tabs or line breaks")]
#[case::a_backslash("art\\*.png", "Use / as the separator, not \\")]
#[case::a_double_slash("art//*.png", "Remove the empty name between //")]
#[case::a_leading_double_slash("//art", "Remove the empty name between //")]
#[case::a_trailing_double_slash("art//", "Remove the empty name between //")]
#[case::dot("./a", "Patterns can't use . or .. as a name")]
#[case::dot_dot("a/../b", "Patterns can't use . or .. as a name")]
#[case::only_dot_dot("..", "Patterns can't use . or .. as a name")]
#[case::never_lock_dot_dot("!../a", "Patterns can't use . or .. as a name")]
#[case::double_star_before_a_name("**.png", "** has to stand alone between /, like **/Library")]
#[case::double_star_after_a_name("Library**", "** has to stand alone between /, like **/Library")]
#[case::triple_star("a/***/b", "** has to stand alone between /, like **/Library")]
#[case::double_star_in_a_group("{**,a}/b", "** has to stand alone between /, like **/Library")]
#[case::nested_groups("{a,{b,c}}", "{ } groups can't be nested")]
#[case::a_closing_brace_alone("a}", "There's a } without a {")]
#[case::a_closing_brace_after_a_group("{a,b}}", "There's a } without a {")]
#[case::an_opening_bracket_alone("[a", "There's a [ without a ]")]
// A ] first in a class is one of its characters, so these aren't closed
#[case::an_empty_class("[]", "There's a [ without a ]")]
#[case::an_empty_negated_class("*.[!]", "There's a [ without a ]")]
#[case::an_empty_caret_negated_class("[^]", "There's a [ without a ]")]
#[case::an_unclosed_class_after_a_posix_class("[[:alpha:]", "There's a [ without a ]")]
#[case::an_unclosed_class_after_an_unknown_posix_class("[[:bogus:]", "There's a [ without a ]")]
#[case::a_backwards_range("[z-a].txt", "Ranges in [ ] go from low to high, like [a-z]")]
#[case::a_backwards_range_to_a_hyphen("[a--]", "Ranges in [ ] go from low to high, like [a-z]")]
#[case::a_backwards_range_in_a_negated_class("[!9-0]", "Ranges in [ ] go from low to high, like [a-z]")]
// A - first in a class is a character, so a range after it starts there
#[case::a_backwards_range_from_a_hyphen_first_in_a_class("[--+]", "Ranges in [ ] go from low to high, like [a-z]")]
// A range after a POSIX class starts where its last range does: `a` for [:alpha:]
#[case::a_range_backwards_from_a_posix_class("[[:alpha:]-B]", "Ranges in [ ] go from low to high, like [a-z]")]
// Without its ], :digit: is characters, so the range starts at the last :
#[case::a_range_backwards_from_what_isnt_a_posix_class("[[:digit:-5]", "Ranges in [ ] go from low to high, like [a-z]")]
#[case::a_range_backwards_to_an_opening_bracket("[a-[]", "Ranges in [ ] go from low to high, like [a-z]")]
// A [ ending a range is a character, even before a :, so this is the range a-[ then characters
#[case::a_range_backwards_to_what_would_start_a_posix_class("[a-[:alpha:]]", "Ranges in [ ] go from low to high, like [a-z]")]
#[case::an_opening_brace_alone("{a,b", "There's a { without a }")]
#[case::a_group_closed_only_inside_a_class("{a,[]}]", "There's a { without a }")]
fn validate_pattern_refuses(#[case] pattern: &str, #[case] expected: &str) {
    assert_eq!(LockRule::validate_pattern(pattern), Err(expected));
}

#[rstest]
#[case::a_branch("main/experiment")]
#[case::a_top_level_branch("main")]
#[case::under_a_branch("main/experiments/*")]
#[case::at_any_depth("*/art-concepts/*")]
#[case::a_group("main/{a,b}")]
#[case::a_class("release-[0-9]*")]
#[case::anything_but_one_character("v?")]
fn validate_excluded_branch_accepts(#[case] excluded_branch: &str) {
    assert_eq!(LockRule::validate_excluded_branch(excluded_branch), Ok(()));
}

#[rstest]
#[case::empty("", "Enter a branch name or pattern")]
#[case::never_lock("!main", "Excluded branches can't start with !")]
#[case::a_leading_slash("/main", "Full branch names don't start or end with /, like main/experiment")]
#[case::a_trailing_slash("main/", "Full branch names don't start or end with /, like main/experiment")]
#[case::only_a_slash("/", "Full branch names don't start or end with /, like main/experiment")]
#[case::a_line_break("main\nother", "Patterns can't contain tabs or line breaks")]
#[case::a_backslash("main\\other", "Use / as the separator, not \\")]
#[case::a_double_slash("main//other", "Remove the empty name between //")]
#[case::dot_dot("main/../other", "Patterns can't use . or .. as a name")]
#[case::double_star_in_a_name("main/**x", "** has to stand alone between /, like **/Library")]
#[case::nested_groups("main/{a,{b}}", "{ } groups can't be nested")]
#[case::a_closing_brace_alone("main}", "There's a } without a {")]
#[case::an_opening_bracket_alone("main/[a", "There's a [ without a ]")]
#[case::an_empty_class("main/[]", "There's a [ without a ]")]
#[case::a_backwards_range("release-[9-0]", "Ranges in [ ] go from low to high, like [a-z]")]
#[case::an_opening_brace_alone("main/{a", "There's a { without a }")]
fn validate_excluded_branch_refuses(#[case] excluded_branch: &str, #[case] expected: &str) {
    assert_eq!(LockRule::validate_excluded_branch(excluded_branch), Err(expected));
}

#[cfg(feature = "non-wasm")]
mod non_wasm {
    use common::db::{lockrule::LockRule, lockrulematcher::LockRuleMatcher};
    use proptest::prelude::*;
    use rstest::rstest;

    /// Text made mostly of the characters globs give a meaning to, with some POSIX classes (one the glob library
    /// doesn't know) and words, since letters on their own rarely make a pattern either side refuses.
    fn glob_text() -> impl Strategy<Value = String> {
        let piece = prop_oneof![
            4 => prop::sample::select(vec!["[", "]", "{", "}", ",", "!", "^", "-", "*", "?", "/", ":"]),
            2 => prop::sample::select(vec!["a", "z", "A", "Z", "0", "9", ".", " ", "é"]),
            2 => prop::sample::select(vec![
                "[:alnum:]", "[:alpha:]", "[:blank:]", "[:cntrl:]", "[:digit:]", "[:graph:]", "[:lower:]", "[:print:]",
                "[:punct:]", "[:space:]", "[:upper:]", "[:xdigit:]", "[:bogus:]", "[:Alpha:]", "[:abcdefghi:]",
            ]),
            1 => prop::sample::select(vec!["**", "main", "png"]),
        ];
        prop::collection::vec(piece, 0..14).prop_map(|pieces| pieces.concat())
    }

    /// The form is stricter than the matcher on purpose for these, which the matcher compiles.
    #[rstest]
    #[case::nested_groups("{a,{b,c}}")]
    #[case::double_star_in_a_name("a**")]
    #[case::a_double_slash("a//b")]
    #[case::dot_dot("../a")]
    fn the_form_refuses_some_patterns_the_matcher_compiles(#[case] pattern: &str) {
        assert!(LockRule::validate_pattern(pattern).is_err());
        assert!(LockRuleMatcher::check_pattern(pattern).is_ok());
    }

    #[rstest]
    #[case::an_empty_class("[]")]
    #[case::an_empty_negated_class("[!]")]
    #[case::an_empty_caret_negated_class("[^]")]
    #[case::a_class_holding_a_brace_then_a_bracket("{a,[]}]")]
    #[case::a_backwards_range("[z-a]")]
    #[case::a_backwards_range_to_a_hyphen("[a--]")]
    #[case::a_backwards_range_in_a_negated_class("[!9-0]")]
    #[case::a_range_backwards_from_a_posix_class("[[:alpha:]-B]")]
    #[case::an_unclosed_class_after_a_posix_class("[[:alpha:]")]
    #[case::an_unclosed_class_after_an_unknown_posix_class("[[:bogus:]")]
    #[case::a_range_backwards_to_an_opening_bracket("[a-[]")]
    #[case::a_range_backwards_to_what_would_start_a_posix_class("[a-[:alpha:]]")]
    fn the_form_refuses_what_the_matcher_cant_compile(#[case] pattern: &str) {
        assert!(LockRuleMatcher::check_pattern(pattern).is_err());
        assert!(LockRule::validate_pattern(pattern).is_err());
        let excluded_branch = format!("main/{pattern}");
        assert!(LockRuleMatcher::check_excluded_branch(&excluded_branch).is_err());
        assert!(LockRule::validate_excluded_branch(&excluded_branch).is_err());
    }

    #[rstest]
    #[case("*.png")]
    #[case("**/Library/*.prefs")]
    #[case("!*.png")]
    #[case("art/")]
    #[case("/root.txt")]
    #[case("**")]
    #[case("*.{png,psd}")]
    #[case("[!]a]-[[:alpha:]-z]")]
    #[case("[]}]{a,b}")]
    #[case("[[:bogus:]]")]
    // Not POSIX classes, so these are characters and the first ] closes the class
    #[case("[[:Alpha:]")]
    #[case("[[:abcdefghi:]")]
    #[case("[[:alpha]")]
    #[case("[[:punct:]-~]")]
    fn the_matcher_compiles_valid_patterns(#[case] pattern: &str) {
        assert_eq!(LockRule::validate_pattern(pattern), Ok(()));
        assert!(LockRuleMatcher::check_pattern(pattern).is_ok());
    }

    /// A range after a POSIX class starts at the low end of the class's last range, as in the glob library, and each
    /// class has its own: the form takes a range ending there and refuses one ending at the character before, and the
    /// matcher agrees. A class the form didn't know would start the range at its `[` instead. A side is left out
    /// where its character is a control character, which a pattern can't hold anyway: the space before ` `, and
    /// DEL, the last range of `[:cntrl:]`.
    #[rstest]
    #[case::alnum("alnum", Some('a'), Some('`'))]
    #[case::alpha("alpha", Some('a'), Some('`'))]
    #[case::blank("blank", Some(' '), None)]
    #[case::cntrl("cntrl", None, Some('~'))]
    #[case::digit("digit", Some('0'), Some('/'))]
    #[case::graph("graph", Some('!'), Some(' '))]
    #[case::lower("lower", Some('a'), Some('`'))]
    #[case::print("print", Some(' '), None)]
    #[case::punct("punct", Some('{'), Some('z'))]
    #[case::space("space", Some(' '), None)]
    #[case::upper("upper", Some('A'), Some('@'))]
    #[case::xdigit("xdigit", Some('a'), Some('`'))]
    fn a_range_after_a_posix_class_starts_at_its_last_range(
        #[case] name: &str,
        #[case] lowest_end: Option<char>,
        #[case] backwards_end: Option<char>,
    ) {
        if let Some(end) = lowest_end {
            let pattern = format!("[[:{name}:]-{end}]");
            assert_eq!(LockRule::validate_pattern(&pattern), Ok(()), "{pattern:?}");
            assert!(LockRuleMatcher::check_pattern(&pattern).is_ok(), "{pattern:?}");
        }
        if let Some(end) = backwards_end {
            let pattern = format!("[[:{name}:]-{end}]");
            assert_eq!(LockRule::validate_pattern(&pattern), Err("Ranges in [ ] go from low to high, like [a-z]"), "{pattern:?}");
            assert!(LockRuleMatcher::check_pattern(&pattern).is_err(), "{pattern:?}");
        }
    }

    #[rstest]
    #[case("main/experiment")]
    #[case("main/experiments/*")]
    #[case("*/art-concepts/*")]
    fn the_matcher_compiles_valid_excluded_branches(#[case] excluded_branch: &str) {
        assert_eq!(LockRule::validate_excluded_branch(excluded_branch), Ok(()));
        assert!(LockRuleMatcher::check_excluded_branch(excluded_branch).is_ok());
    }

    proptest! {
        #[test]
        fn a_pattern_the_form_accepts_compiles(pattern in glob_text()) {
            if LockRule::validate_pattern(&pattern).is_ok() {
                let compiled = LockRuleMatcher::check_pattern(&pattern);
                prop_assert!(compiled.is_ok(), "{:?} compiles with {:?}", pattern, compiled);
            }
        }

        #[test]
        fn an_excluded_branch_the_form_accepts_compiles(excluded_branch in glob_text()) {
            if LockRule::validate_excluded_branch(&excluded_branch).is_ok() {
                let compiled = LockRuleMatcher::check_excluded_branch(&excluded_branch);
                prop_assert!(compiled.is_ok(), "{:?} compiles with {:?}", excluded_branch, compiled);
            }
        }
    }
}
