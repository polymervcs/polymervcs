mod command;
mod config;
mod error;
mod ipc;

mod watchers;

use std::fs;

use clap::Parser;
use config::Config;
use error::Error;
use notify::{event::ModifyKind, EventKind};
use tokio::task::JoinSet;
use watchers::workspace;

#[tokio::main]
async fn main() -> Result<(), Error> {
    let cli = command::Cli::parse();

    if let Some(command) = cli.command {
        return command::run(&command);
    }

    let config_path = dirs::config_dir().unwrap().join("version-control/config.toml");
    let mut workspace_join = JoinSet::new();

    loop {
        let Some(Ok(config_event)) = watchers::config::watch(&config_path)?.recv().await else {
            continue
        };

        let EventKind::Modify(modify) = config_event.kind else {
            continue
        };

        let ModifyKind::Data(_) = modify else {
            continue;  
        };
        
        let config_str = fs::read_to_string(&config_path)?;
        let config = toml::from_str::<Config>(&config_str)?;
        
        workspace_join.shutdown().await;

        for workspace in config.workspaces {
            workspace_join.spawn(workspace::watch(workspace));
        }
    } 
}

