//! `ServerUrl`: the server addresses users type, how they're stored and saved, and the request URLs built from them.

use std::net::{Ipv4Addr, Ipv6Addr};

use common::auth::validation::serverurl::{ServerUrl, needs_tls};
use proptest::prelude::*;
use rstest::rstest;
use serde_json::json;
use url::Host;

/// What `try_new` says about an empty address.
const EMPTY: &str = "Enter a server address, like pvcs.example.com or 192.168.1.20:3000";

/// What `try_new` says about any other address it refuses, `address` being the one typed without surrounding whitespace.
fn invalid(address: &str) -> String {
    format!("{address} isn't a server address, like pvcs.example.com or 192.168.1.20:3000")
}

/// What deserializing adds to `try_new`'s message, naming the type (nutype adds it).
fn deserializing(message: impl std::fmt::Display) -> String {
    format!("{message} Expected valid ServerUrl")
}

/// Deserializing `address` (as a saved config is read) gives what `try_new` does, or refuses it with the same message.
fn assert_deserializing_agrees_with_try_new(address: &str) {
    let deserialized = serde_json::from_value::<ServerUrl>(json!(address)).map_err(|err| err.to_string());
    let new = ServerUrl::try_new(address).map_err(deserializing);
    assert_eq!(deserialized, new, "deserializing and try_new disagree on {address:?}");
}

#[rstest]
// The scheme follows from the host: TLS for a domain name, none for an IP address or localhost.
#[case::domain("pvcs.example.com", "pvcs.example.com", "https://pvcs.example.com/")]
#[case::domain_with_port("pvcs.example.com:8443", "pvcs.example.com:8443", "https://pvcs.example.com:8443/")]
#[case::domain_in_capitals("PVCS.Example.COM", "pvcs.example.com", "https://pvcs.example.com/")]
#[case::domain_with_a_trailing_dot("pvcs.example.com.", "pvcs.example.com.", "https://pvcs.example.com./")]
#[case::international_domain("bücher.example", "xn--bcher-kva.example", "https://xn--bcher-kva.example/")]
#[case::ipv4("192.168.1.20", "192.168.1.20", "http://192.168.1.20/")]
#[case::ipv4_with_port("192.168.1.20:3000", "192.168.1.20:3000", "http://192.168.1.20:3000/")]
#[case::ipv6("[::1]", "[::1]", "http://[::1]/")]
#[case::ipv6_with_port("[::1]:3000", "[::1]:3000", "http://[::1]:3000/")]
#[case::localhost("localhost", "localhost", "http://localhost/")]
#[case::localhost_with_port("localhost:3000", "localhost:3000", "http://localhost:3000/")]
#[case::under_localhost("pvcs.localhost", "pvcs.localhost", "http://pvcs.localhost/")]
#[case::localhost_in_capitals_with_a_trailing_dot("LOCALHOST.", "localhost.", "http://localhost./")]
#[case::localhost_as_a_subdomain("localhost.example.com", "localhost.example.com", "https://localhost.example.com/")]
#[case::ending_in_localhost_without_a_dot("mylocalhost", "mylocalhost", "https://mylocalhost/")]
// A scheme typed is dropped, in any case, since the host decides it.
#[case::http_on_a_domain("http://pvcs.example.com", "pvcs.example.com", "https://pvcs.example.com/")]
#[case::https_on_an_ip("https://192.168.1.20:3000", "192.168.1.20:3000", "http://192.168.1.20:3000/")]
#[case::scheme_in_capitals("HTTPS://pvcs.example.com", "pvcs.example.com", "https://pvcs.example.com/")]
#[case::scheme_in_mixed_case("hTtP://localhost:3000", "localhost:3000", "http://localhost:3000/")]
// Whitespace, trailing slashes, paths.
#[case::surrounding_whitespace(" \t pvcs.example.com \n", "pvcs.example.com", "https://pvcs.example.com/")]
#[case::whitespace_around_a_scheme("  https://pvcs.example.com  ", "pvcs.example.com", "https://pvcs.example.com/")]
#[case::trailing_slash("pvcs.example.com/", "pvcs.example.com", "https://pvcs.example.com/")]
#[case::trailing_slashes("192.168.1.20:3000//", "192.168.1.20:3000", "http://192.168.1.20:3000/")]
#[case::path("pvcs.example.com/pvcs", "pvcs.example.com/pvcs", "https://pvcs.example.com/pvcs")]
#[case::path_with_a_trailing_slash("https://example.com/a/pvcs/", "example.com/a/pvcs", "https://example.com/a/pvcs")]
#[case::path_with_a_space("pvcs.example.com/my pvcs", "pvcs.example.com/my%20pvcs", "https://pvcs.example.com/my%20pvcs")]
#[case::path_with_a_scheme_in_it("pvcs.example.com/a://b", "pvcs.example.com/a://b", "https://pvcs.example.com/a://b")]
#[case::path_with_a_scheme_in_it_after_a_scheme(
    "https://pvcs.example.com/a://b",
    "pvcs.example.com/a://b",
    "https://pvcs.example.com/a://b"
)]
#[case::path_ending_in_a_scheme_separator("A/://", "a/:", "https://a/:")]
// Ports that are the default for a scheme. A domain is parsed again as https, so `:80` stays and `:443` goes.
#[case::http_port_on_a_domain("pvcs.example.com:80", "pvcs.example.com:80", "https://pvcs.example.com:80/")]
#[case::http_port_on_a_domain_typed_as_http("http://pvcs.example.com:80", "pvcs.example.com:80", "https://pvcs.example.com:80/")]
#[case::https_port_on_a_domain("pvcs.example.com:443", "pvcs.example.com", "https://pvcs.example.com/")]
#[case::http_port_on_an_ip("192.168.1.20:80", "192.168.1.20", "http://192.168.1.20/")]
#[case::https_port_on_an_ip("192.168.1.20:443", "192.168.1.20:443", "http://192.168.1.20:443/")]
fn accepted(#[case] address: &str, #[case] server_url: &str, #[case] url: &str) -> Result<(), anyhow::Error> {
    let parsed = ServerUrl::try_new(address)?;
    assert_eq!(parsed.as_str(), server_url);
    assert_eq!(parsed.to_url()?.as_str(), url);
    assert_eq!(ServerUrl::try_new(server_url)?, parsed, "parsing what's stored again");
    assert_eq!(ServerUrl::try_new(url)?, parsed, "parsing the URL again");
    assert_deserializing_agrees_with_try_new(address);
    Ok(())
}

#[rstest]
#[case::empty("")]
#[case::only_whitespace(" \t\n ")]
fn an_empty_address_gets_its_own_message(#[case] address: &str) {
    assert_eq!(ServerUrl::try_new(address).unwrap_err().to_string(), EMPTY);
    assert_deserializing_agrees_with_try_new(address);
}

#[rstest]
#[case::other_scheme("ftp://pvcs.example.com")]
#[case::other_scheme_on_an_ip("ftp://192.168.1.20")]
#[case::other_scheme_with_a_plus("git+ssh://pvcs.example.com")]
#[case::other_scheme_with_surrounding_whitespace("  ftp://pvcs.example.com\n")]
#[case::scheme_only("https://")]
#[case::scheme_without_slashes("https:pvcs.example.com")]
#[case::username("user@pvcs.example.com")]
#[case::username_and_password("user:secret@pvcs.example.com")]
#[case::password_only(":secret@pvcs.example.com")]
#[case::username_after_a_scheme("https://user@192.168.1.20")]
#[case::query("pvcs.example.com?a=1")]
#[case::empty_query("pvcs.example.com/?")]
#[case::fragment("pvcs.example.com#top")]
#[case::empty_fragment("192.168.1.20:3000/#")]
#[case::no_host(":3000")]
#[case::space_in_the_host("pvcs example.com")]
#[case::port_out_of_range("pvcs.example.com:65536")]
#[case::port_not_a_number("pvcs.example.com:https")]
#[case::unclosed_ipv6("[::1:3000")]
#[case::ip_out_of_range("192.168.1.256")]
fn refused(#[case] address: &str) {
    assert_eq!(ServerUrl::try_new(address).unwrap_err().to_string(), invalid(address.trim()));
    assert_deserializing_agrees_with_try_new(address);
}

#[rstest]
#[case::domain("pvcs.example.com", "https://pvcs.example.com/api/v1/sync")]
#[case::ip("192.168.1.20:3000", "http://192.168.1.20:3000/api/v1/sync")]
#[case::path("pvcs.example.com/pvcs", "https://pvcs.example.com/pvcs/api/v1/sync")]
fn extend_adds_segments_after_any_path(#[case] address: &str, #[case] url: &str) -> Result<(), anyhow::Error> {
    assert_eq!(ServerUrl::try_new(address)?.extend(["api", "v1", "sync"])?.extended_server_url, url);
    Ok(())
}

/// An address saved by hand with a scheme, a trailing slash or the wrong scheme reads back as `try_new` stores it.
#[rstest]
#[case::with_a_scheme("https://pvcs.example.com", "pvcs.example.com", "https://pvcs.example.com/api/v1/sync")]
#[case::with_a_trailing_slash("pvcs.example.com/pvcs/", "pvcs.example.com/pvcs", "https://pvcs.example.com/pvcs/api/v1/sync")]
#[case::with_the_wrong_scheme("https://192.168.1.20:3000/", "192.168.1.20:3000", "http://192.168.1.20:3000/api/v1/sync")]
fn an_address_saved_by_hand_reads_back_as_try_new_stores_it(
    #[case] saved: &str,
    #[case] stored: &str,
    #[case] url: &str,
) -> Result<(), anyhow::Error> {
    let server_url = serde_json::from_value::<ServerUrl>(json!(saved))?;
    assert_eq!(server_url.as_str(), stored);
    assert_eq!(server_url.extend(["api", "v1", "sync"])?.extended_server_url, url);
    Ok(())
}

#[test]
fn is_saved_as_the_address_alone() -> Result<(), anyhow::Error> {
    let server_url = ServerUrl::try_new("https://pvcs.example.com:8443/pvcs/")?;
    assert_eq!(serde_json::to_value(&server_url)?, json!("pvcs.example.com:8443/pvcs"));
    assert_eq!(serde_json::from_value::<ServerUrl>(serde_json::to_value(&server_url)?)?, server_url);
    Ok(())
}

#[rstest]
#[case::empty("", EMPTY.to_owned())]
#[case::another_scheme("ftp://pvcs.example.com", invalid("ftp://pvcs.example.com"))]
#[case::a_username("user@pvcs.example.com", invalid("user@pvcs.example.com"))]
fn an_address_saved_by_hand_that_try_new_refuses_does_not_read(#[case] saved: &str, #[case] message: String) {
    let err = serde_json::from_value::<ServerUrl>(json!(saved)).unwrap_err();
    assert_eq!(err.to_string(), deserializing(message));
}

/// What's shown and what's saved are the address as stored, which is also what `as_str` gives.
#[test]
fn displays_as_it_is_stored() -> Result<(), anyhow::Error> {
    let server_url = ServerUrl::try_new(" HTTP://PVCS.Example.com/ ")?;
    assert_eq!(server_url.as_str(), "pvcs.example.com");
    assert_eq!(server_url.to_string(), "pvcs.example.com");
    assert_eq!(String::from(server_url), "pvcs.example.com");
    Ok(())
}

#[test]
fn extend_escapes_each_segment() -> Result<(), anyhow::Error> {
    let server_url = ServerUrl::try_new("pvcs.example.com")?;
    let extended = server_url.extend(["a b", "x/y", "x\\y", "é", "100%", "?#", "a:b"])?;
    assert_eq!(extended.extended_server_url, "https://pvcs.example.com/a%20b/x%2Fy/x%5Cy/%C3%A9/100%25/%3F%23/a:b");
    Ok(())
}

#[test]
fn extend_with_no_segments_gives_the_server_root() -> Result<(), anyhow::Error> {
    let extended = ServerUrl::try_new("pvcs.example.com")?.extend(Vec::<String>::new())?;
    assert_eq!(extended.extended_server_url, "https://pvcs.example.com/");
    Ok(())
}

#[rstest]
#[case::domain(Host::Domain("pvcs.example.com"), true)]
#[case::localhost(Host::Domain("localhost"), false)]
#[case::localhost_in_capitals(Host::Domain("LocalHost"), false)]
#[case::localhost_with_a_trailing_dot(Host::Domain("localhost."), false)]
#[case::under_localhost(Host::Domain("a.b.localhost"), false)]
#[case::under_localhost_in_capitals_with_a_trailing_dot(Host::Domain("PVCS.LOCALHOST."), false)]
#[case::localhost_as_a_subdomain(Host::Domain("localhost.example.com"), true)]
#[case::ending_in_localhost_without_a_dot(Host::Domain("mylocalhost"), true)]
#[case::ipv4(Host::Ipv4(Ipv4Addr::new(192, 168, 1, 20)), false)]
#[case::ipv6(Host::Ipv6(Ipv6Addr::LOCALHOST), false)]
fn needs_tls_for_domain_names_other_than_localhost(#[case] host: Host<&str>, #[case] tls: bool) {
    assert_eq!(needs_tls(&host), tls);
}

/// Addresses made of the parts users type: whitespace, a scheme, a host, a port and a path.
fn typed_address() -> impl Strategy<Value = String> {
    let whitespace = "[ \t\n]{0,2}";
    let scheme = prop_oneof![Just(""), Just("http://"), Just("https://"), Just("HTTP://"), Just("hTtPs://")];
    let host = prop_oneof![
        "[a-zA-Z][a-zA-Z0-9-]{0,8}(\\.[a-zA-Z][a-zA-Z0-9-]{0,8}){0,3}\\.?",
        "([a-z]{1,8}\\.)?[lL][oO][cC][aA][lL][hH][oO][sS][tT]\\.?",
        any::<Ipv4Addr>().prop_map(|ip| ip.to_string()),
        any::<Ipv6Addr>().prop_map(|ip| format!("[{ip}]")),
    ];
    let port = prop::option::of(any::<u16>()).prop_map(|port| port.map(|port| format!(":{port}")).unwrap_or_default());
    // Path characters, including `:` so `://` can come up, `%` with and without hex digits, and a space.
    let path = "(/[a-zA-Z0-9 ._~%:@!$&'()*+,;=-]{0,6}){0,4}";
    (whitespace, scheme, host, port, path, whitespace)
        .prop_map(|(before, scheme, host, port, path, after)| format!("{before}{scheme}{host}{port}{path}{after}"))
}

/// Text that's mostly URL punctuation, so it runs into the edge cases of parsing more often than `any::<String>()`.
fn url_like_text() -> impl Strategy<Value = String> {
    "[a-zA-Z0-9.:/\\\\@?#\\[\\]% \t\n-]{0,24}"
}

/// Everything that should hold for any address: `try_new` doesn't panic, deserializing agrees with it, and what it
/// accepts is stored in a form that it accepts again unchanged, with or without the scheme `to_url` adds, and that
/// saves and reads back unchanged.
fn check_address(address: &str) -> Result<(), TestCaseError> {
    assert_deserializing_agrees_with_try_new(address);
    let Ok(parsed) = ServerUrl::try_new(address) else { return Ok(()) };
    let stored = parsed.as_str();
    prop_assert!(!stored.contains(char::is_whitespace), "{stored:?} has whitespace");
    prop_assert!(!stored.ends_with('/'), "{stored:?} ends with /");
    let again = ServerUrl::try_new(stored).map_err(|err| TestCaseError::fail(format!("{stored:?}: {err}")))?;
    prop_assert_eq!(&again, &parsed, "parsing what's stored again");
    let url = parsed.to_url().map_err(|err| TestCaseError::fail(format!("{stored:?}: {err}")))?;
    let host = url.host().expect("a host");
    prop_assert_eq!(url.scheme(), if needs_tls(&host) { "https" } else { "http" }, "{}", url);
    prop_assert!(url.username().is_empty() && url.password().is_none(), "{}", url);
    prop_assert!(url.query().is_none() && url.fragment().is_none(), "{}", url);
    let from_url = ServerUrl::try_new(url.as_str()).map_err(|err| TestCaseError::fail(format!("{url}: {err}")))?;
    prop_assert_eq!(&from_url, &parsed, "parsing the URL again");
    let saved = serde_json::to_value(&parsed).map_err(|err| TestCaseError::fail(format!("{stored:?}: {err}")))?;
    prop_assert_eq!(&saved, &json!(stored), "saving it");
    let read_back = serde_json::from_value::<ServerUrl>(saved).map_err(|err| TestCaseError::fail(format!("{stored:?}: {err}")))?;
    prop_assert_eq!(&read_back, &parsed, "reading it back");
    Ok(())
}

proptest! {
    #[test]
    fn typed_addresses_are_accepted_and_parse_again_unchanged(address in typed_address()) {
        // A label starting with `xn--` must be valid punycode, which random letters seldom are.
        prop_assume!(!address.to_ascii_lowercase().contains("xn--"));
        if let Err(err) = ServerUrl::try_new(&address) {
            prop_assert!(false, "{:?} was refused: {}", address, err);
        }
        check_address(&address)?;
    }

    #[test]
    fn url_like_text_parses_again_unchanged(address in url_like_text()) {
        check_address(&address)?;
    }

    #[test]
    fn any_text_parses_again_unchanged(address in any::<String>()) {
        check_address(&address)?;
    }
}
