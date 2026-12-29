//! Which addresses webhooks can only send to if the server's settings allow private ones.

use super::*;

#[test]
fn private_addresses() {
    for address in [
        "0.0.0.0", "10.0.0.1", "100.64.0.1", "100.127.255.255", "127.0.0.1", "127.255.0.1", "169.254.169.254",
        "172.16.0.1", "172.31.255.255", "192.0.0.1", "192.168.1.20", "198.18.0.1", "224.0.0.1", "255.255.255.255",
        "::", "::1", "fc00::1", "fd12:3456::1", "fe80::1", "ff02::1",
        // IPv6 addresses holding an IPv4 one: mapped, NAT64, Teredo and 6to4
        "::ffff:127.0.0.1", "::ffff:192.168.1.20", "64:ff9b::7f00:1", "2001::1", "2002:7f00:1::",
    ] {
        assert!(is_private_address(address.parse().unwrap()), "{address}");
    }
}

#[test]
fn public_addresses() {
    for address in [
        "1.1.1.1", "9.255.255.255", "11.0.0.0", "100.63.255.255", "100.128.0.0", "126.255.255.255", "128.0.0.0",
        "169.253.255.255", "172.15.255.255", "172.32.0.0", "192.167.255.255", "192.169.0.0", "223.255.255.255",
        "::ffff:1.1.1.1", "2606:4700:4700::1111", "2a00:1450::1",
    ] {
        assert!(!is_private_address(address.parse().unwrap()), "{address}");
    }
}

#[test]
fn urls_with_a_private_host() {
    for (url, expected) in [
        ("http://localhost:8080/hook", true),
        ("http://LOCALHOST./hook", true),
        ("http://ci.localhost/hook", true),
        ("http://192.168.1.20:8080/hook", true),
        ("http://[::1]/hook", true),
        ("http://[::ffff:10.0.0.1]/hook", true),
        // Other ways to write 127.0.0.1
        ("http://127.1/hook", true),
        ("http://2130706433/hook", true),
        ("http://0x7f.0.0.1/hook", true),
        ("https://1.1.1.1/hook", false),
        ("https://ci.example.com/hook", false),
        ("https://localhost.example.com/hook", false),
    ] {
        assert_eq!(has_private_host(&url.parse().unwrap()), expected, "{url}");
    }
}
