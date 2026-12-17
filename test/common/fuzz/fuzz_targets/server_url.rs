//! A server address as a person types it, or edits into a saved config: any text, through `ServerUrl::try_new` and
//! `TryFrom<String>` (which deserializing uses).
//!
//! Neither may panic, they must agree on whether it's valid and why not, and an address `try_new` accepts is stored in
//! a form it accepts again unchanged, with or without the scheme `to_url` adds, and that `extend` can add to.

#![no_main]

use common::auth::validation::serverurl::{ServerUrl, needs_tls};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|address: &str| {
    let parsed = ServerUrl::try_new(address);
    let converted = ServerUrl::try_from(address.to_owned()).map_err(|err| err.to_string());
    assert_eq!(converted, parsed.as_ref().map(Clone::clone).map_err(ToString::to_string), "try_from and try_new disagree about {address:?}");
    let Ok(parsed) = parsed else { return };

    let stored = parsed.as_str();
    assert!(!stored.contains(char::is_whitespace), "{stored:?} has whitespace");
    assert!(!stored.ends_with('/'), "{stored:?} ends with /");
    let again = ServerUrl::try_new(stored).unwrap_or_else(|err| panic!("{stored:?} is refused: {err}"));
    assert_eq!(again, parsed, "{stored:?} parses to something else");

    let url = parsed.to_url().unwrap_or_else(|err| panic!("{stored:?} has no URL: {err}"));
    let host = url.host().expect("a host");
    assert_eq!(url.scheme(), if needs_tls(&host) { "https" } else { "http" }, "{url}");
    assert!(url.username().is_empty() && url.password().is_none(), "{url}");
    assert!(url.query().is_none() && url.fragment().is_none(), "{url}");
    let from_url = ServerUrl::try_new(url.as_str()).unwrap_or_else(|err| panic!("{url} is refused: {err}"));
    assert_eq!(from_url, parsed, "{url} parses to something else");

    let extended = parsed.extend(["api", "a b"]).unwrap_or_else(|err| panic!("{stored:?} can't be extended: {err}"));
    assert!(extended.extended_server_url.ends_with("/api/a%20b"), "{}", extended.extended_server_url);
});
