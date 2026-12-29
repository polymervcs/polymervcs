//! `WebhookUrl`, the addresses webhooks send to, and checking the rest of a webhook's settings, as its form does.

use common::auth::{eventtype::EventType, validation::webhookurl::WebhookUrl, webhooksettings::WebhookSettings};
use rstest::rstest;
use serde_json::json;

#[rstest]
#[case::https("https://ci.example.com/hook", "https://ci.example.com/hook")]
#[case::http("http://ci.example.com/hook", "http://ci.example.com/hook")]
#[case::ip_address_with_port("http://192.168.1.20:8080/hook", "http://192.168.1.20:8080/hook")]
#[case::no_path("https://ci.example.com", "https://ci.example.com/")]
#[case::a_query("https://ci.example.com/hook?job=1&token=abc", "https://ci.example.com/hook?job=1&token=abc")]
#[case::surrounding_whitespace(" https://ci.example.com/hook\n", "https://ci.example.com/hook")]
#[case::capitals("HTTPS://CI.Example.com/Hook", "https://ci.example.com/Hook")]
fn webhook_url_accepts(#[case] address: &str, #[case] expected: &str) {
    let url = WebhookUrl::try_new(address).unwrap();
    assert_eq!(url.as_str(), expected);
    assert_eq!(url.to_url().unwrap().as_str(), expected);
    assert_eq!(serde_json::from_value::<WebhookUrl>(json!(address)).unwrap(), url);
}

#[rstest]
#[case::empty("  ", "Enter the address to send events to, like https://ci.example.com/hook")]
#[case::no_scheme("ci.example.com/hook", "Enter a full address, like https://ci.example.com/hook")]
#[case::no_host("https://", "Enter a full address, like https://ci.example.com/hook")]
#[case::a_domain_and_port("localhost:8080", "Webhook addresses start with https:// or http://")]
#[case::another_scheme("ftp://ci.example.com/hook", "Webhook addresses start with https:// or http://")]
#[case::a_file("file:///etc/passwd", "Webhook addresses start with https:// or http://")]
#[case::a_username("https://user@ci.example.com/hook", "Webhook addresses can't have a username or password")]
#[case::a_password("https://:secret@ci.example.com/hook", "Webhook addresses can't have a username or password")]
#[case::a_fragment("https://ci.example.com/hook#top", "Webhook addresses can't have a # part, as it's never sent")]
fn webhook_url_refuses(#[case] address: &str, #[case] expected: &str) {
    assert_eq!(WebhookUrl::try_new(address).unwrap_err().to_string(), expected);
    assert!(serde_json::from_value::<WebhookUrl>(json!(address)).is_err());
}

#[rstest]
#[case::a_name("Build server", Ok(()))]
#[case::empty("", Err("Enter a name for the webhook"))]
#[case::only_spaces("  ", Err("Enter a name for the webhook"))]
#[case::a_line_break("Build\nserver", Err("Webhook names can't contain tabs or line breaks"))]
fn webhook_names(#[case] name: &str, #[case] expected: Result<(), &str>) {
    assert_eq!(WebhookSettings::validate_name(name), expected);
}

#[test]
fn a_webhook_needs_an_event() {
    assert_eq!(WebhookSettings::validate_event_types(&[]), Err("Choose at least one event"));
    assert_eq!(WebhookSettings::validate_event_types(&[EventType::CommitCreated]), Ok(()));
}

#[rstest]
#[case::a_branch("main/experiment", Ok(()))]
#[case::under_a_branch("main/releases/*", Ok(()))]
#[case::empty("", Err("Enter a branch name or pattern"))]
#[case::negated("!main", Err("Branch patterns can't start with !"))]
#[case::a_leading_slash("/main", Err("Full branch names don't start or end with /, like main/experiment"))]
#[case::an_open_class("main/[a", Err("There's a [ without a ]"))]
fn webhook_branch_patterns(#[case] pattern: &str, #[case] expected: Result<(), &str>) {
    assert_eq!(WebhookSettings::validate_branch_pattern(pattern), expected);
}
