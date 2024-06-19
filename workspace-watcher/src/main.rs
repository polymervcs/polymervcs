mod command;
mod config;
mod error;
mod ipc;

mod watchers;

use std::{path::PathBuf, sync::OnceLock};

use clap::Parser;
use error::Error;
use notify::{event::ModifyKind, EventKind};
use tokio::{join, task::JoinSet};
use watchers::{config::read, workspace};

fn config_path() -> &'static PathBuf {
    static CONFIG_PATH: OnceLock<PathBuf> = OnceLock::new();
    CONFIG_PATH.get_or_init(|| {
        dirs::config_dir().unwrap().join("version-control/config.toml")
    })
}

#[tokio::main]
async fn main() -> Result<(), Error> {
    let cli = command::Cli::parse();

    if let Some(command) = cli.command {
        return command::run(&command);
    }
    
    let mut workspace_conn_join = JoinSet::new();
    let mut workspace_watch_join = JoinSet::new();
    let mut workspace_recv_join = JoinSet::new();

    loop {
        let Some(Ok(config_event)) = watchers::config::watch(config_path())?.recv().await else {
            continue
        };

        let EventKind::Modify(modify) = config_event.kind else {
            continue
        };

        let ModifyKind::Data(_) = modify else {
            continue;  
        };

        let config = read(config_path())?;
        
        join!(
            workspace_conn_join.shutdown(),
            workspace_watch_join.shutdown(),
            workspace_recv_join.shutdown(),
        );

        for workspace in config.workspaces {
            let (conn, ipc_tx, ipc_rx) = ipc::init(&workspace).await?;

            workspace_conn_join.spawn(conn);
            workspace_watch_join.spawn(workspace::watch(workspace, ipc_tx));
            workspace_recv_join.spawn(workspace::receive(ipc_rx, config_path()));
        }
    } 
}
