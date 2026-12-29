use reqwest::dns::{Addrs, Name, Resolve, Resolving};
use tokio::net::lookup_host;

use crate::webhooks::privateaddress::is_private_address;

/// Looks up domain names, leaving out private addresses. The addresses it gives are the ones that get connected to, so a
/// name can't give a public address when it's checked and a private one when it's used.
#[derive(Debug)]
pub(crate) struct PublicResolver;

/// A domain name that only leads to private addresses.
#[derive(Debug, thiserror::Error)]
#[error("it leads to a private address")]
pub(crate) struct OnlyPrivateAddresses;

impl Resolve for PublicResolver {
    fn resolve(&self, name: Name) -> Resolving {
        Box::pin(async move {
            // The request's own port replaces port 0
            let mut addresses = lookup_host((name.as_str(), 0)).await?
                .filter(|address| !is_private_address(address.ip()))
                .peekable();
            if addresses.peek().is_none() {
                return Err(OnlyPrivateAddresses.into());
            }
            Ok(Box::new(addresses.collect::<Vec<_>>().into_iter()) as Addrs)
        })
    }
}

#[cfg(test)]
#[path = "../../../test/server/unit/webhooks/publicresolver.rs"]
mod tests;
