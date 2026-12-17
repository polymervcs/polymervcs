//! `Email` and `Password`: what a person types to sign in, checked when made, and kept as typed.

use common::auth::validation::{email::Email, password::Password};
use proptest::prelude::*;
use rstest::rstest;
use serde_json::json;

/// What `Email::new` says about anything it refuses.
const NOT_AN_EMAIL: &str = "Enter a valid email address";

/// What `Password::new` says about an empty password.
const NO_PASSWORD: &str = "Enter a password";

mod email {
    use super::*;

    // An address alone, as `email_address` (and so `lettre`, which sends the server's emails) reads one
    #[rstest]
    #[case::plain("someone@example.com")]
    #[case::capitals_kept("Some.One@Example.COM")]
    #[case::plus_and_dots("some.one+pvcs@mail.example.com")]
    #[case::symbols_before_the_at("a!#$%&'*+/=?^_`{|}~-@example.com")]
    #[case::domain_without_a_dot("someone@localhost")]
    #[case::ipv4_literal("someone@[192.168.1.20]")]
    #[case::ipv6_literal("someone@[::1]")]
    #[case::international_domain("someone@bücher.example")]
    // The forms RFC 5322 allows beyond what a browser's email field takes
    #[case::quoted_local_part("\"some one\"@example.com")]
    #[case::domain_literal_only_checked_for_its_characters("someone@[192.168.1.256]")]
    #[case::local_part_of_64("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa@example.com")]
    fn accepted(#[case] typed: &str) -> Result<(), anyhow::Error> {
        let email = Email::new(typed)?;
        assert_eq!(email.as_str(), typed, "kept as typed");
        assert_eq!(email.to_string(), typed);
        assert_eq!(String::from(email.clone()), typed);
        assert_eq!(serde_json::from_value::<Email>(json!(typed))?, email, "deserializing");
        Ok(())
    }

    #[rstest]
    #[case::empty("")]
    #[case::no_at("someone.example.com")]
    #[case::nothing_before_the_at("@example.com")]
    #[case::nothing_after_the_at("someone@")]
    #[case::two_ats("some@one@example.com")]
    #[case::space_before_the_at("some one@example.com")]
    #[case::space_in_the_domain("someone@exa mple.com")]
    #[case::surrounding_whitespace(" someone@example.com ")]
    #[case::trailing_newline("someone@example.com\n")]
    #[case::domain_starting_with_a_dot("someone@.example.com")]
    #[case::domain_ending_with_a_dot("someone@example.com.")]
    #[case::domain_with_two_dots_together("someone@example..com")]
    #[case::domain_label_starting_with_a_hyphen("someone@-example.com")]
    #[case::space_in_a_domain_literal("someone@[192.168 .1.20]")]
    // Display text, which `email_address` takes by default
    #[case::display_text("Some One <someone@example.com>")]
    #[case::quoted_display_text("\"Some One\" <someone@example.com>")]
    #[case::angle_brackets_alone("<someone@example.com>")]
    #[case::local_part_of_65("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa@example.com")]
    fn refused(#[case] typed: &str) {
        assert_eq!(Email::new(typed).unwrap_err().to_string(), NOT_AN_EMAIL, "{typed:?}");
        let err = serde_json::from_value::<Email>(json!(typed)).unwrap_err();
        assert_eq!(err.to_string(), NOT_AN_EMAIL, "deserializing {typed:?}");
    }

    /// Domains ignore case, so addresses differing only there are equal, though each is kept as typed. Local parts
    /// may not ignore case, so they're compared as they are.
    #[test]
    fn only_the_domain_ignores_case() -> Result<(), anyhow::Error> {
        let typed = Email::new("someone@Example.COM")?;
        assert_eq!(typed, Email::new("someone@example.com")?);
        assert_eq!(typed.as_str(), "someone@Example.COM");
        assert_ne!(typed, Email::new("SomeOne@example.com")?);
        Ok(())
    }

    #[test]
    fn is_serialized_as_the_address_alone() -> Result<(), anyhow::Error> {
        assert_eq!(serde_json::to_value(Email::new("Some.One@example.com")?)?, json!("Some.One@example.com"));
        Ok(())
    }

    proptest! {
        /// Deserializing agrees with `new` on any text, and whatever is accepted is kept as typed.
        #[test]
        fn deserializing_agrees_with_new(typed in "[a-zA-Z0-9.@\\[\\]:+ -]{0,16}|.{0,16}") {
            let new = Email::new(&typed).map_err(|err| err.to_string());
            let deserialized = serde_json::from_value::<Email>(json!(typed)).map_err(|err| err.to_string());
            prop_assert_eq!(&deserialized, &new);
            if let Ok(email) = new {
                prop_assert_eq!(email.as_str(), typed.as_str());
            }
        }
    }
}

mod password {
    use super::*;

    /// What `Debug` shows for every password, whatever it is
    const REDACTED: &str = "Password { password: SecretBox<str>([REDACTED]) }";

    /// Any password but an empty one, kept exactly as typed: how strong it must be is checked apart from this.
    #[rstest]
    #[case::one_character("a")]
    #[case::only_a_space(" ")]
    #[case::surrounding_whitespace("  a password\n")]
    #[case::weak("password")]
    #[case::quotes_backslashes_and_braces(" p\"ä\\ss\n{}&= ")]
    #[case::not_ascii("пароль密码🔑")]
    #[case::a_nul("a\0b")]
    fn accepted(#[case] typed: &str) -> Result<(), anyhow::Error> {
        let password = Password::new(typed)?;
        assert_eq!(password.expose_secret(), typed, "kept as typed");
        assert_eq!(password.clone().expose_secret(), typed, "cloned");
        assert_eq!(Password::try_from(typed.to_owned())?.expose_secret(), typed, "from a String");
        assert_eq!(serde_json::from_value::<Password>(json!(typed))?.expose_secret(), typed, "deserializing");
        Ok(())
    }

    #[test]
    fn an_empty_password_is_refused() {
        assert_eq!(Password::new("").unwrap_err().to_string(), NO_PASSWORD);
        assert_eq!(Password::try_from(String::new()).unwrap_err().to_string(), NO_PASSWORD, "from a String");
        let err = serde_json::from_value::<Password>(json!("")).unwrap_err();
        assert_eq!(err.to_string(), NO_PASSWORD, "deserializing");
    }

    /// So a password logged by mistake, alone or inside something else, doesn't show
    #[rstest]
    #[case::short("a")]
    #[case::like_the_redaction("[REDACTED]")]
    #[case::long("correct horse battery staple")]
    fn debug_never_shows_it(#[case] typed: &str) -> Result<(), anyhow::Error> {
        let password = Password::new(typed)?;
        assert_eq!(format!("{password:?}"), REDACTED);
        assert_eq!(format!("{:?}", Some(password)), format!("Some({REDACTED})"));
        Ok(())
    }
}
