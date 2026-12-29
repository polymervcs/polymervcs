//! How the settings given when the server starts are layered over the saved ones.

use super::*;

fn start(saved: ServerConfig, args: &[&str]) -> ServerConfig {
    ServerConfig::merge(saved, Cli::try_parse_from(["pvcsserver"].iter().chain(args)).unwrap()).unwrap()
}

#[test]
fn webhooks_cannot_use_private_addresses_unless_enabled() {
    assert!(!serde_json::from_str::<ServerConfig>("{}").unwrap().webhook_private_addresses, "in a config saved without the setting");
    let config = start(ServerConfig::default(), &[]);
    assert!(!config.webhook_private_addresses);

    let config = start(config, &["--webhook-private-addresses"]);
    assert!(config.webhook_private_addresses);
    let config = start(config, &[]);
    assert!(config.webhook_private_addresses, "it's kept for the next start");
    let config = start(config, &["--webhook-private-addresses", "false"]);
    assert!(!config.webhook_private_addresses);
}
