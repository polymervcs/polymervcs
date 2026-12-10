use rstest::rstest;

use super::*;

fn assert_splits(command: &str, expected: &[&str]) {
    let expected = expected.iter().map(|arg| arg.to_string()).collect::<Vec<_>>();
    assert_eq!(split_command(command), Some(expected), "splitting {command:?}");
}

// Both platforms split these the same way
#[rstest]
#[case::a_program_alone("meld", &["meld"])]
#[case::any_whitespace_separates("tool  a\tb\nc", &["tool", "a", "b", "c"])]
#[case::placeholders_in_double_quotes("tool \"$OLD\" \"$NEW\"", &["tool", "$OLD", "$NEW"])]
#[case::a_quoted_part_of_an_argument("tool --out=\"$MERGED\"", &["tool", "--out=$MERGED"])]
#[case::a_quoted_program_with_spaces("\"/opt/My Tool/tool\" \"$OLD\"", &["/opt/My Tool/tool", "$OLD"])]
#[case::a_quoted_switch_with_spaces("tool /title1=\"Old file\" \"$OLD\"", &["tool", "/title1=Old file", "$OLD"])]
#[case::an_escaped_quote_inside_quotes("tool \"a\\\"b\"", &["tool", "a\"b"])]
#[case::an_escaped_quote_outside_quotes("tool \\\"x\\\"", &["tool", "\"x\""])]
#[case::a_backslash_inside_quotes_before_a_letter("tool \"a\\b\"", &["tool", "a\\b"])]
#[case::a_doubled_backslash_before_a_quote("tool a\\\\\"b c\"", &["tool", "a\\b c"])]
#[case::a_quoted_path_ending_in_an_escaped_backslash("tool \"C:\\Dir\\\\\"", &["tool", "C:\\Dir\\"])]
#[case::a_hash_inside_a_word("tool a#b", &["tool", "a#b"])]
#[case::empty("", &[])]
#[case::only_whitespace("   \t\n", &[])]
fn splits_the_same_everywhere(#[case] command: &str, #[case] expected: &[&str]) {
    assert_splits(command, expected);
}

#[cfg(not(windows))]
mod posix {
    use rstest::rstest;

    use super::*;

    #[rstest]
    #[case::placeholders_in_single_quotes("tool '$OLD'", &["tool", "$OLD"])]
    #[case::single_quotes_with_spaces("tool --out='a b'", &["tool", "--out=a b"])]
    #[case::a_backslash_in_single_quotes_is_kept("tool 'a\\b'", &["tool", "a\\b"])]
    #[case::a_backslash_escapes_a_space("tool a\\ b", &["tool", "a b"])]
    #[case::a_backslash_escapes_a_dollar_in_double_quotes("tool \"a\\$b\"", &["tool", "a$b"])]
    // Which is why Windows doesn't split this way
    #[case::backslashes_in_a_windows_path_are_escapes("C:\\Tools\\x.exe \"$MERGED\"", &["C:Toolsx.exe", "$MERGED"])]
    #[case::adjacent_quoted_parts_join("tool \"$OLD\"\"$NEW\"", &["tool", "$OLD$NEW"])]
    #[case::an_empty_double_quoted_argument_is_kept("tool \"\" x", &["tool", "", "x"])]
    #[case::an_empty_single_quoted_argument_is_kept("tool ''", &["tool", ""])]
    #[case::only_an_empty_argument("\"\"", &[""])]
    // As in a shell, a word starting with # starts a comment, which runs to the end of the line
    #[case::a_hash_starting_a_word_is_a_comment("tool $OLD#x #comment \"$NEW\"", &["tool", "$OLD#x"])]
    #[case::a_comment_ends_at_a_newline("tool #comment\n\"$NEW\"", &["tool", "$NEW"])]
    fn splits_like_a_posix_shell(#[case] command: &str, #[case] expected: &[&str]) {
        assert_splits(command, expected);
    }

    #[rstest]
    #[case::an_unclosed_double_quote("tool \"unclosed")]
    #[case::an_unclosed_single_quote("tool 'unclosed")]
    #[case::an_unclosed_quoted_program("\"/opt/My Tool/tool $OLD")]
    #[case::a_quote_closed_by_an_escaped_quote("tool \"a\\\"")]
    #[case::a_trailing_backslash("tool trailing\\")]
    #[case::a_windows_folder_with_a_trailing_backslash("tool C:\\Dir\\")]
    #[case::a_quoted_path_ending_in_a_backslash("\"C:\\Dir\\\" x")]
    fn refuses_what_a_shell_would(#[case] command: &str) {
        assert_eq!(split_command(command), None, "splitting {command:?}");
    }

    proptest::proptest! {
        // Arguments quoted the way a POSIX shell takes them come back as they were
        #[test]
        fn shell_quoted_arguments_split_back(args in proptest::collection::vec("[^\0]*", 1..6)) {
            let command = shlex::try_join(args.iter().map(String::as_str)).unwrap();
            proptest::prop_assert_eq!(split_command(&command), Some(args));
        }
    }
}

#[cfg(windows)]
mod windows {
    use rstest::rstest;

    use super::*;

    #[rstest]
    // A backslash is a directory separator
    #[case::a_windows_path("C:\\Tools\\x.exe \"$MERGED\"", &["C:\\Tools\\x.exe", "$MERGED"])]
    #[case::a_quoted_program_in_program_files(
        "\"C:\\Program Files\\Tool\\tool.exe\" \"$OLD\" \"$NEW\"",
        &["C:\\Program Files\\Tool\\tool.exe", "$OLD", "$NEW"],
    )]
    #[case::a_folder_with_a_trailing_backslash("tool C:\\Dir\\", &["tool", "C:\\Dir\\"])]
    #[case::a_trailing_backslash("tool trailing\\", &["tool", "trailing\\"])]
    #[case::a_backslash_before_a_space("tool a\\ b", &["tool", "a\\", "b"])]
    #[case::a_backslash_before_a_dollar_in_quotes("tool \"a\\$b\"", &["tool", "a\\$b"])]
    // Single quotes aren't quotes
    #[case::single_quotes_are_kept("tool '$OLD'", &["tool", "'$OLD'"])]
    #[case::single_quotes_with_spaces("tool --out='a b'", &["tool", "--out='a", "b'"])]
    #[case::an_empty_single_quoted_argument("tool ''", &["tool", "''"])]
    // An unclosed quote runs to the end
    #[case::an_unclosed_double_quote("tool \"unclosed", &["tool", "unclosed"])]
    #[case::an_unclosed_quote_with_spaces("tool \"a b", &["tool", "a b"])]
    #[case::an_unclosed_single_quote("tool 'unclosed", &["tool", "'unclosed"])]
    #[case::a_hash_is_not_a_comment("tool $OLD#x #comment \"$NEW\"", &["tool", "$OLD#x", "#comment", "$NEW"])]
    // VC++ 2008 rules: "" inside quotes is a quote
    #[case::a_doubled_quote_inside_quotes("tool \"a\"\"b\"", &["tool", "a\"b"])]
    #[case::adjacent_quoted_placeholders("tool \"$OLD\"\"$NEW\"", &["tool", "$OLD\"$NEW"])]
    // Known winsplit behavior: empty arguments are dropped, and a quoted program ending in \ escapes its closing quote
    #[case::an_empty_argument_is_dropped("tool \"\" x", &["tool", "x"])]
    #[case::only_an_empty_argument("\"\"", &[])]
    #[case::a_quoted_path_ending_in_a_backslash("\"C:\\Dir\\\" x", &["C:\\Dir\" x"])]
    fn splits_like_a_windows_program(#[case] command: &str, #[case] expected: &[&str]) {
        assert_splits(command, expected);
    }
}

mod placeholders {
    use rstest::rstest;

    use super::*;

    const PLACEHOLDERS: [(&str, &str); 3] = [("$OLD", "/tmp/old.txt"), ("$NEW", "/ws/$OLD.txt"), ("$OLDER", "never")];

    #[rstest]
    #[case::none("--wait", "--wait")]
    #[case::empty("", "")]
    #[case::alone("$NEW", "/ws/$OLD.txt")]
    #[case::inside_text("--left=$OLD,x", "--left=/tmp/old.txt,x")]
    #[case::one_after_another("$OLD$NEW", "/tmp/old.txt/ws/$OLD.txt")]
    #[case::the_same_one_twice("$OLD $OLD", "/tmp/old.txt /tmp/old.txt")]
    #[case::the_first_name_that_matches_wins("$OLDER", "/tmp/old.txtER")]
    #[case::a_lone_dollar_sign("$ $$ a$", "$ $$ a$")]
    #[case::a_dollar_sign_before_a_placeholder("$$OLD", "$/tmp/old.txt")]
    #[case::a_name_in_lower_case("$old", "$old")]
    #[case::a_name_cut_short("$OL", "$OL")]
    #[case::text_that_isnt_ascii("é$OLDü", "é/tmp/old.txtü")]
    fn are_replaced_once_from_the_start(#[case] arg: &str, #[case] expected: &str) {
        assert_eq!(replace_placeholders(vec![arg.to_string()], &PLACEHOLDERS).unwrap(), [expected]);
    }

    #[test]
    fn each_argument_is_replaced_on_its_own() {
        let args = ["tool", "$NEW", "", "-o$OLD", "$OLD$NEW"].map(str::to_string).to_vec();
        let expected = ["tool", "/ws/$OLD.txt", "", "-o/tmp/old.txt", "/tmp/old.txt/ws/$OLD.txt"];
        assert_eq!(replace_placeholders(args, &PLACEHOLDERS).unwrap(), expected);
    }
}
