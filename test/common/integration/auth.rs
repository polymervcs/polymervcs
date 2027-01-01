//! Password strength, how an invite or password reset link was delivered, and the developer role's default
//! permissions.

use std::collections::HashSet;

use common::auth::{
    Score, get_password_strength,
    linkdelivery::LinkDelivery,
    permission::PermissionType,
    role::ROLE_DEVELOPER_DEFAULT_PERMISSIONS,
    validate_password,
};
use rstest::rstest;

// The scores are zxcvbn's, so a zxcvbn upgrade may move them. A score of 3 takes an estimated 10^8 guesses.
#[rstest]
#[case::empty("", Score::Zero)]
#[case::a_common_password("password", Score::Zero)]
#[case::a_common_password_with_a_capital_and_a_digit("Password1", Score::Zero)]
#[case::a_keyboard_row("qwertyuiop", Score::Zero)]
#[case::a_repeated_character("aaaaaaaaaaaaaaaaaaaaaaaa", Score::Zero)]
#[case::a_common_password_with_a_digit("hunter2", Score::One)]
#[case::a_word_with_substitutions("tr0ub4dour", Score::One)]
#[case::six_random_characters("kd8sjw", Score::One)]
#[case::two_words("correcthorse", Score::Two)]
#[case::a_word_with_substitutions_and_symbols("Tr0ub4dour&3", Score::Two)]
#[case::seven_random_characters("kd8sjwq", Score::Two)]
#[case::eight_random_characters_the_strongest_refused("kd8sjwqp", Score::Two)]
#[case::nine_random_characters_the_weakest_accepted("kd8sjwqpm", Score::Three)]
#[case::ten_random_characters("kd8sjwqpmz", Score::Three)]
#[case::eleven_random_characters("kd8sjwqpmzx", Score::Four)]
#[case::three_words("correcthorsebattery", Score::Four)]
#[case::four_words_with_spaces("correct horse battery staple", Score::Four)]
fn password_strength(#[case] password: &str, #[case] score: Score) {
    assert_eq!(get_password_strength(password), score);
}

#[rstest]
#[case::score_zero("password")]
#[case::score_one("hunter2")]
#[case::score_two("correcthorse")]
#[case::score_two_just_below_three("kd8sjwqp")]
fn a_password_scoring_below_three_is_refused(#[case] password: &str) {
    let err = validate_password(password).unwrap_err();
    assert_eq!(err.code, "Password too weak");
}

#[rstest]
#[case::score_three_just_above_two("kd8sjwqpm")]
#[case::score_three("kd8sjwqpmz")]
#[case::score_four("correct horse battery staple")]
fn a_password_scoring_three_or_more_is_accepted(#[case] password: &str) {
    assert_eq!(validate_password(password), Ok(()));
}

#[test]
fn an_emailed_link_is_not_handed_back() {
    assert_eq!(LinkDelivery::Emailed.unsent_link(), None);
}

#[test]
fn a_link_with_no_mailer_is_handed_back() {
    let delivery = LinkDelivery::NoMailer { link: "https://pvcs.example.com/invite/abc".to_string() };
    assert_eq!(delivery.unsent_link(), Some("https://pvcs.example.com/invite/abc"));
}

#[test]
fn a_link_that_failed_to_email_is_handed_back() {
    let delivery = LinkDelivery::EmailFailed { link: "https://pvcs.example.com/reset/abc".to_string() };
    assert_eq!(delivery.unsent_link(), Some("https://pvcs.example.com/reset/abc"));
}

#[test]
fn the_developer_role_gets_no_permission_twice() {
    let unique: HashSet<_> = ROLE_DEVELOPER_DEFAULT_PERMISSIONS.iter().collect();
    assert_eq!(unique.len(), ROLE_DEVELOPER_DEFAULT_PERMISSIONS.len());
}

/// A new permission makes this fail, as a reminder to decide whether developers get it by default.
#[test]
fn the_developer_role_gets_every_permission_but_these() {
    let all: HashSet<_> = enum_iterator::all::<PermissionType>().collect();
    assert_eq!(all.len(), 34, "a permission was added or removed: does the developer role get it by default?");

    let developer: HashSet<_> = ROLE_DEVELOPER_DEFAULT_PERMISSIONS.iter().cloned().collect();
    let withheld: HashSet<_> = all.difference(&developer).cloned().collect();
    let expected = HashSet::from([
        PermissionType::BranchEdit,
        PermissionType::BranchDelete,
        PermissionType::CommitEdit,
        PermissionType::CommitDelete,
        PermissionType::LockRelease,
        PermissionType::LockRuleEdit,
        PermissionType::UserCreate,
        PermissionType::UserDelete,
        PermissionType::UserResetPassword,
        PermissionType::UserEditRole,
        PermissionType::ServiceUserEdit,
        PermissionType::RoleEdit,
        PermissionType::WebhookList,
        PermissionType::WebhookEdit,
        PermissionType::EventStream,
    ]);
    assert_eq!(withheld, expected);
}

/// Where developers may only change their own branches, commits or locks, they get the `...Own` permission and not
/// the one for everyone's.
#[test]
fn the_developer_role_gets_only_the_own_version_of_each_permission() {
    let developer: HashSet<_> = ROLE_DEVELOPER_DEFAULT_PERMISSIONS.iter().cloned().collect();
    for (own, anyones) in [
        (PermissionType::BranchEditOwn, PermissionType::BranchEdit),
        (PermissionType::BranchDeleteOwn, PermissionType::BranchDelete),
        (PermissionType::CommitEditOwn, PermissionType::CommitEdit),
        (PermissionType::CommitDeleteOwn, PermissionType::CommitDelete),
        (PermissionType::LockReleaseOwn, PermissionType::LockRelease),
    ] {
        assert!(developer.contains(&own), "{own}");
        assert!(!developer.contains(&anyones), "{anyones}");
    }
}
