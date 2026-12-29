use std::net::IpAddr;

use common::auth::validation::serverurl::needs_tls;
use ipnet::{Ipv4Net, Ipv6Net};
use url::{Host, Url};

// The IPv4 ranges that only reach this machine or the networks it's on, or no single machine:
// https://www.iana.org/assignments/iana-ipv4-special-registry
const PRIVATE_IPV4: &[Ipv4Net] = &[
    ipv4([0, 0, 0, 0], 8), // This machine
    ipv4([10, 0, 0, 0], 8),
    ipv4([100, 64, 0, 0], 10), // Shared by a provider's customers, and used by Tailscale
    ipv4([127, 0, 0, 0], 8),
    ipv4([169, 254, 0, 0], 16), // Link-local, which cloud providers answer with a machine's credentials
    ipv4([172, 16, 0, 0], 12),
    ipv4([192, 0, 0, 0], 24),
    ipv4([192, 168, 0, 0], 16),
    ipv4([198, 18, 0, 0], 15), // Benchmarking
    ipv4([224, 0, 0, 0], 4), // Multicast
    ipv4([240, 0, 0, 0], 4), // Reserved, and broadcast
];

// Every public IPv6 address is in this range...
const PUBLIC_IPV6: Ipv6Net = ipv6([0x2000, 0], 3);
// ...except these, which hold an IPv4 address that can be a private one (Teredo and 6to4).
const TUNNEL_IPV6: &[Ipv6Net] = &[ipv6([0x2001, 0], 32), ipv6([0x2002, 0], 16)];

const fn ipv4([a, b, c, d]: [u8; 4], prefix: u8) -> Ipv4Net {
    Ipv4Net::new_assert(std::net::Ipv4Addr::new(a, b, c, d), prefix)
}

const fn ipv6([a, b]: [u16; 2], prefix: u8) -> Ipv6Net {
    Ipv6Net::new_assert(std::net::Ipv6Addr::new(a, b, 0, 0, 0, 0, 0, 0), prefix)
}

/// Whether `address` is on this machine or a private network, rather than the internet.
pub(crate) fn is_private_address(address: IpAddr) -> bool {
    match address.to_canonical() {
        IpAddr::V4(address) => PRIVATE_IPV4.iter().any(|range| range.contains(&address)),
        IpAddr::V6(address) => !PUBLIC_IPV6.contains(&address) || TUNNEL_IPV6.iter().any(|range| range.contains(&address)),
    }
}

/// Whether `url`'s host is itself a private address, or `localhost`. Any other domain name can still lead to a private
/// address, which is only known once it's looked up.
pub(crate) fn has_private_host(url: &Url) -> bool {
    match url.host() {
        Some(Host::Ipv4(address)) => is_private_address(address.into()),
        Some(Host::Ipv6(address)) => is_private_address(address.into()),
        Some(host @ Host::Domain(_)) => !needs_tls(&host),
        None => false,
    }
}

#[cfg(test)]
#[path = "../../../test/server/unit/webhooks/privateaddress.rs"]
mod tests;
