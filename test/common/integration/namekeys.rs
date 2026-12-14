//! `paths::name_key` and `paths::path_key`: which names some file system reads as one name. Two names are one if
//! they're equal once Unicode-normalized and case-folded (Unicode's canonical caseless match), the strictest of what
//! APFS, NTFS and Linux's case-folding folders ignore.

use common::paths::{name_key, path_key};
use proptest::prelude::*;
use rstest::rstest;
use unicode_normalization::UnicodeNormalization;
use common::testing::rp;

#[rstest]
#[case::ascii_case("README.md", "readme.MD")]
#[case::sharp_s_folds_to_two_letters("straße", "STRASSE")]
#[case::sharp_s_and_ss("straße", "strasse")]
#[case::capital_sharp_s("ẞ", "ss")]
#[case::long_s("ſ", "s")]
#[case::kelvin_sign("\u{212A}", "k")]
#[case::ohm_sign("\u{2126}", "ω")]
#[case::angstrom_sign("\u{212B}", "å")]
#[case::ligature("ﬁle", "FILE")]
#[case::final_sigma("ΟΔΟΣ", "οδος")]
#[case::composed_and_decomposed("\u{E9}", "e\u{301}")]
#[case::composed_capital_and_decomposed("\u{C9}", "e\u{301}")]
#[case::hangul_syllable_and_jamo("\u{D55C}", "\u{1112}\u{1161}\u{11AB}")]
#[case::iota_subscript("\u{1FB3}", "αι")]
#[case::decomposed_iota_subscript("α\u{345}", "ΑΙ")]
#[case::dotted_capital_i("İ", "i\u{307}")]
#[case::non_ascii_folders("ÄPFEL", "äpfel")]
fn one_name(#[case] a: &str, #[case] b: &str) {
    assert_eq!(name_key(a), name_key(b), "{a:?} and {b:?}");
}

#[rstest]
#[case::different_letters("a", "b")]
#[case::sharp_s_and_one_s("ß", "s")]
#[case::dotted_capital_i_and_i("İ", "i")]
#[case::dotless_i_and_i("ı", "i")]
#[case::fullwidth_letter("Ａ", "A")]
#[case::hfs_ignorable_still_counts("a\u{200C}b", "ab")]
#[case::byte_order_mark_still_counts("\u{FEFF}a", "a")]
#[case::trailing_dot("a.txt", "a.txt.")]
#[case::trailing_space("a.txt", "a.txt ")]
#[case::accent_and_none("é", "e")]
fn two_names(#[case] a: &str, #[case] b: &str) {
    assert_ne!(name_key(a), name_key(b), "{a:?} and {b:?}");
}

#[test]
fn a_path_key_is_each_names_key() {
    assert_eq!(path_key(&rp("Docs/STRAẞE/Read\u{E9}.MD")), "docs/strasse/reade\u{301}.md");
    assert_eq!(path_key(&rp("")), "");
}

proptest! {
    #[test]
    fn a_key_is_its_own_key(name in "\\PC{0,12}") {
        let key = name_key(&name);
        prop_assert_eq!(name_key(&key), key);
    }

    #[test]
    fn composed_and_decomposed_are_one_name(name in "\\PC{0,12}") {
        let composed = name.nfc().collect::<String>();
        let decomposed = name.nfd().collect::<String>();
        prop_assert_eq!(name_key(&composed), name_key(&name));
        prop_assert_eq!(name_key(&decomposed), name_key(&name));
    }

    #[test]
    fn ascii_names_in_any_case_are_one_name(name in "[ -~]{0,12}") {
        prop_assert_eq!(name_key(&name.to_ascii_uppercase()), name_key(&name.to_ascii_lowercase()));
    }

    // `undo` sorts by path key so what's in a folder comes next to it
    #[test]
    fn a_folders_key_is_a_folder_of_the_key_of_what_is_in_it(folder in "[^/]{1,6}(/[^/]{1,6}){0,2}", name in "[^/]{1,6}") {
        let inside_key = path_key(&rp(&format!("{folder}/{name}")));
        let folder_key = path_key(&rp(&folder));
        prop_assert!(inside_key.is_under(&folder_key), "{inside_key:?} isn't under {folder_key:?}");
    }
}
