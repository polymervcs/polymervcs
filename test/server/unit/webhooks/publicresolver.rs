//! Looking up the domain names of webhooks that can't be on a private network.

use super::*;

#[tokio::test]
async fn a_name_that_only_leads_to_private_addresses_is_refused() {
    let Err(err) = PublicResolver.resolve("localhost".parse().unwrap()).await else { panic!("localhost was looked up") };
    assert!(err.is::<OnlyPrivateAddresses>(), "{err}");
}

// Looking up an IP address gives it back, with no DNS server needed
#[tokio::test]
async fn public_addresses_are_given() {
    let Ok(addresses) = PublicResolver.resolve("1.1.1.1".parse().unwrap()).await else { panic!("1.1.1.1 was refused") };
    assert_eq!(addresses.map(|address| address.ip().to_string()).collect::<Vec<_>>(), ["1.1.1.1"]);
}
