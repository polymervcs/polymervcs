//! `ServiceName`, the names of service users and their tokens.

use common::auth::validation::servicename::ServiceName;
use rstest::rstest;
use serde_json::json;

#[rstest]
#[case::a_word("jenkins", "jenkins")]
#[case::words("Build server 2", "Build server 2")]
#[case::surrounding_whitespace(" jenkins\n", "jenkins")]
#[case::another_alphabet("ビルド", "ビルド")]
fn service_name_accepts(#[case] name: &str, #[case] expected: &str) {
    let service_name = ServiceName::try_new(name).unwrap();
    assert_eq!(service_name.as_str(), expected);
    assert_eq!(serde_json::from_value::<ServiceName>(json!(name)).unwrap(), service_name);
}

#[rstest]
#[case::empty("", "Enter a name")]
#[case::only_spaces("  ", "Enter a name")]
#[case::a_line_break("Build\nserver", "Names can't contain tabs or line breaks")]
#[case::an_email_address("admin@example.com", "Names can't contain @, so they aren't taken for an email address")]
fn service_name_refuses(#[case] name: &str, #[case] expected: &str) {
    assert_eq!(ServiceName::try_new(name).unwrap_err().to_string(), expected);
    assert!(serde_json::from_value::<ServiceName>(json!(name)).is_err());
}
