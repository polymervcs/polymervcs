//! `paths::component`, which checks each name of a commit's paths. Ported from `gix-validate`'s own tests
//! of its `path` module (`gix-validate/tests/validate/path.rs` at gitoxide `541b4db`, MIT), with `.git` made `.pvcs`,
//! the cases for options and `.gitmodules` left out, and cases added for what was changed (see the module's docs).

use common::paths::{component, component::Error, component_is_windows_device};
use rstest::rstest;

#[test]
fn windows_devices() {
    for device in ["con", "CONIN$", "lpt1.txt", "AUX", "Prn", "NUL", "COM9", "nul.a.b "] {
        assert!(component_is_windows_device(device), "{device:?}");
    }
    for not_device in ["coni", "CONIN", "lpt", "AUXi", "aPrn", "NULl", "COM", "a.nul.b "] {
        assert!(!component_is_windows_device(not_device), "{not_device:?}");
    }
}

#[rstest]
#[case::ascii("ascii-only_and-that")]
#[case::unicode("😁👍👌")]
#[case::not_dot_pvcs_longer(".pvcsu")]
#[case::not_dot_pvcs_shorter(".pvc")]
#[case::not_dot_pvcs_shorter_ntfs_8_3("pvc~1")]
#[case::not_dot_pvcs_longer_ntfs_8_3("pvcsu~1")]
#[case::not_dot_pvcs_longer_hfs(".p\u{200c}vcsu")]
#[case::not_dot_pvcs_shorter_hfs(".p\u{200c}vc")]
#[case::com_0_lower("com0")]
#[case::com_without_number_0_lower("comm")]
#[case::conout_without_dollar_with_extension("conout.c")]
#[case::conin_without_dollar_with_extension("conin.c")]
#[case::conin_without_dollar("conin")]
#[case::not_con("com")]
#[case::also_not_con("co")]
#[case::con_as_middle("x.CON.zip")]
#[case::con_after_space(" CON")]
#[case::con_after_space_mixed(" coN.tar.xz")]
#[case::not_nul("null")]
// What's left of `ntfs_gitmodules`' valid names
#[case::dot_pvcs_then_more(".pvcs x")]
#[case::dot_pvcs_then_an_extension(".pvcs .x")]
#[case::space_then_dot_pvcs(" .pvcs")]
#[case::two_dots_then_pvcs("..pvcs")]
#[case::pvcs("pvcs")]
#[case::short_name_without_a_number("PVCS~")]
#[case::short_name_with_two_tildes("PVCS~~1")]
#[case::short_name_with_a_letter("PVCS~X")]
#[case::short_name_with_more_after_it("PVCS~1X")]
#[case::short_name_of_another_name("PVC~1")]
// Added: the HFS+-ignorable characters are only ignored on their own, and a dotless name in another case is fine
#[case::hfs_ignorable_only_without_the_dot("p\u{200c}vcs")]
#[case::ignore_rules(".pvcsignore")]
#[case::ignore_rules_longer(".pvcsignore2")]
#[case::ignore_rules_without_its_dot("pvcsignore")]
#[case::ignore_rules_with_an_extension(".PVCSIGNORE.txt")]
fn valid(#[case] input: &str) {
    assert_eq!(component(input), Ok(input));
}

#[rstest]
#[case::empty("", Error::Empty)]
#[case::dot_pvcs_lower(".pvcs", Error::DotPvcsDir)]
#[case::dot_pvcs_lower_hfs(".p\u{200c}vcs", Error::DotPvcsDir)]
#[case::dot_pvcs_mixed_hfs_simple(".Pvcs", Error::DotPvcsDir)]
#[case::dot_pvcs_upper(".PVCS", Error::DotPvcsDir)]
#[case::starts_with_dot_pvcs_with_backslashes(r".pvcs\db\pvcs.db", Error::PathSeparator)]
#[case::dot_pvcs_upper_hfs(".PVCS\u{200e}", Error::DotPvcsDir)]
#[case::dot_pvcs_upper_ntfs_8_3("PVCS~1", Error::DotPvcsDir)]
#[case::dot_pvcs_mixed(".pVcS", Error::DotPvcsDir)]
#[case::dot_pvcs_mixed_ntfs_8_3("pVcS~1", Error::DotPvcsDir)]
#[case::dot_pvcs_mixed_hfs("\u{206e}.pVcs", Error::DotPvcsDir)]
#[case::ntfs_stream_default_implicit("file::$DATA", Error::WindowsIllegalCharacter)]
#[case::ntfs_stream_explicit("file:ANYTHING_REALLY:$DATA", Error::WindowsIllegalCharacter)]
#[case::not_dot_pvcs_trailing_space(".pvcs x ", Error::WindowsIllegalCharacter)]
#[case::not_dot_pvcs_trailing_stream(".pvcs,:$DATA", Error::WindowsIllegalCharacter)]
#[case::path_separator_slash_between("a/b", Error::PathSeparator)]
#[case::path_separator_slash_leading("/a", Error::PathSeparator)]
#[case::path_separator_slash_trailing("a/", Error::PathSeparator)]
#[case::path_separator_slash_only("/", Error::PathSeparator)]
#[case::backslashes(r"\", Error::PathSeparator)]
#[case::path_separator_backslash_between(r"a\b", Error::PathSeparator)]
#[case::path_separator_backslash_leading(r"\a", Error::PathSeparator)]
#[case::path_separator_backslash_trailing(r"a\", Error::PathSeparator)]
#[case::aux_mixed("Aux", Error::WindowsReservedName)]
#[case::aux_with_extension("aux.c", Error::WindowsReservedName)]
#[case::com_lower("com1", Error::WindowsReservedName)]
#[case::com_upper_with_extension("COM9.c", Error::WindowsReservedName)]
#[case::trailing_space("win32 ", Error::WindowsIllegalCharacter)]
#[case::trailing_dot("win32.", Error::WindowsIllegalCharacter)]
#[case::trailing_dot_dot("win32 . .", Error::WindowsIllegalCharacter)]
#[case::colon_inbetween("colon:separates", Error::WindowsIllegalCharacter)]
#[case::left_arrow("arrow<left", Error::WindowsIllegalCharacter)]
#[case::right_arrow("arrow>right", Error::WindowsIllegalCharacter)]
#[case::apostrophe("a\"b", Error::WindowsIllegalCharacter)]
#[case::pipe("a|b", Error::WindowsIllegalCharacter)]
#[case::questionmark("a?b", Error::WindowsIllegalCharacter)]
#[case::asterisk("a*b", Error::WindowsIllegalCharacter)]
#[case::lpt_mixed_with_number("LPt8", Error::WindowsReservedName)]
#[case::nul_mixed("NuL", Error::WindowsReservedName)]
#[case::prn_mixed_with_extension("PrN.abc", Error::WindowsReservedName)]
#[case::con("CON", Error::WindowsReservedName)]
#[case::con_with_extension("CON.abc", Error::WindowsReservedName)]
#[case::con_with_middle("CON.tar.xz", Error::WindowsReservedName)]
#[case::con_mixed_with_middle("coN.tar.xz ", Error::WindowsReservedName)]
#[case::dot_dot("..", Error::Relative)]
#[case::single_dot(".", Error::Relative)]
#[case::conout_mixed_with_extension("ConOut$  .xyz", Error::WindowsReservedName)]
#[case::conin_mixed("conIn$  ", Error::WindowsReservedName)]
#[case::drive_letters("c:", Error::WindowsPathPrefix)]
#[case::virtual_drive_letters("֍:", Error::WindowsPathPrefix)]
#[case::unc_net_path(r"\\host", Error::PathSeparator)]
#[case::unc_path(r"\\?\pictures", Error::PathSeparator)]
#[case::unc_device_path(r"\\.\pictures", Error::PathSeparator)]
#[case::unc_nt_obj_path(r"\??\pictures", Error::PathSeparator)]
// Added: control characters, names that are only dots and spaces, and the changes from Git's rules
#[case::control_character("a\u{1}b", Error::WindowsIllegalCharacter)]
#[case::newline("a\nb", Error::WindowsIllegalCharacter)]
#[case::three_dots("...", Error::WindowsIllegalCharacter)]
#[case::dot_dot_space(".. ", Error::WindowsIllegalCharacter)]
#[case::only_a_space(" ", Error::WindowsIllegalCharacter)]
#[case::long_s(".pvc\u{17f}", Error::DotPvcsDir)]
// Only HFS+ reads this as `.pvcs`, as Windows doesn't leave out the zero-width character
#[case::long_s_hfs(".p\u{200c}vc\u{17f}", Error::DotPvcsDir)]
#[case::long_s_ntfs_trailing_dot(".pvc\u{17f}.", Error::DotPvcsDir)]
#[case::long_s_ntfs_8_3("pvc\u{17f}~1", Error::DotPvcsDir)]
#[case::later_ntfs_8_3("PVCS~12", Error::DotPvcsDir)]
#[case::ntfs_8_3_zero("PVCS~0", Error::DotPvcsDir)]
#[case::byte_order_mark_hfs("\u{feff}.pvcs", Error::DotPvcsDir)]
#[case::folder_stream(".pvcs::$INDEX_ALLOCATION", Error::DotPvcsDir)]
// Added: `.pvcsignore` spelled any other way some system reads as it
#[case::ignore_rules_upper(".PVCSIGNORE", Error::PvcsIgnoreSpelling)]
#[case::ignore_rules_mixed(".PvcsIgnore", Error::PvcsIgnoreSpelling)]
#[case::ignore_rules_long_s(".pvc\u{17f}ignore", Error::PvcsIgnoreSpelling)]
#[case::ignore_rules_hfs(".pvcs\u{200c}ignore", Error::PvcsIgnoreSpelling)]
#[case::ignore_rules_byte_order_mark_hfs("\u{feff}.pvcsignore", Error::PvcsIgnoreSpelling)]
#[case::ignore_rules_trailing_dot(".pvcsignore.", Error::WindowsIllegalCharacter)]
fn invalid(#[case] input: &str, #[case] expected: Error) {
    assert_eq!(component(input), Err(expected));
}

/// Ported from `ntfs_gitmodules`: the names NTFS reads as `.pvcs`.
#[test]
fn ntfs_dot_pvcs() {
    for invalid in [
        ".pvcs", ".Pvcs", ".pvcS", ".pvcs ", ".pvcs.", ".pvcs  ", ".pvcs. ", ".pvcs .", ".pvcs..", ".pvcs   ",
        ".pvcs.  ", ".pvcs . ", ".pvcs  .", ".Pvcs ", ".Pvcs.", ".Pvcs  ", ".Pvcs. ", ".Pvcs .", ".Pvcs..",
        ".Pvcs   ", ".Pvcs.  ", ".Pvcs . ", ".Pvcs  .", "PVCS~1", "pvcs~1", "PVCS~2", "pVcs~3", "PVCS~4",
        "PVCS~1 ", "pvCs~2.", "PVCS~3  ", "pvcs~4. ", "PVcS~1 .", "pvcs~2   ", "PVCS~3.  ", "pvcS~4 . ",
        ".pvcs:$DATA", "pvcs~4 . :$DATA",
    ] {
        assert_eq!(component(invalid), Err(Error::DotPvcsDir), "{invalid:?}");
    }
}

#[test]
fn messages_follow_the_name() {
    let cases = [
        ("", Error::Empty, r#""" is empty: a path can't start or end with `/`, or have two together"#),
        ("a\\b", Error::PathSeparator, r#""a\\b" has a `/` or `\`, which separate folders"#),
        ("c:", Error::WindowsPathPrefix, r#""c:" starts with a drive on Windows"#),
        ("CON", Error::WindowsReservedName, r#""CON" is a device on Windows"#),
        (
            "a?",
            Error::WindowsIllegalCharacter,
            r#""a?" can't be written on Windows, which refuses names ending in a dot or space, or with control characters or any of <>:"|?*"#,
        ),
        (".PVCS", Error::DotPvcsDir, r#"".PVCS" names the workspace's `.pvcs` folder on some systems"#),
        ("..", Error::Relative, r#"".." names the folder it's in, or the one above it"#),
        (
            ".PVCSIGNORE",
            Error::PvcsIgnoreSpelling,
            r#"".PVCSIGNORE" is `.pvcsignore` spelled another way: only `.pvcsignore` holds ignore rules, and some systems would write one over the other"#,
        ),
    ];
    for (name, error, message) in cases {
        assert_eq!(component(name), Err(error), "{name:?}");
        assert_eq!(format!("{name:?} {error}"), message);
    }
}
