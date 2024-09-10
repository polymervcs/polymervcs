mod command;

mod watchers;

use clap::Parser;
use common::{ipc, localconfig::localconfig::{self, LocalConfig}, pvcserror::PVCSError};
use notify::{event::ModifyKind, EventKind};
use tokio::{join, task::JoinSet};
use watchers::workspace;

#[tokio::main]
async fn main() -> Result<(), PVCSError> {
    let cli = command::Cli::parse();

    if let Some(command) = cli.command {
        return command::run(&command);
    }
    
    let mut workspace_conn_join = JoinSet::new();
    let mut workspace_watch_join = JoinSet::new();
    let mut workspace_recv_join = JoinSet::new();

    loop {
        let Some(Ok(config_event)) = watchers::config::watch(&LocalConfig::path())?.recv().await else {
            continue
        };

        let EventKind::Modify(modify) = config_event.kind else {
            continue
        };

        let ModifyKind::Data(_) = modify else {
            continue;  
        };

        let config = localconfig::LocalConfig::read(&LocalConfig::path())?;
        
        join!(
            workspace_conn_join.shutdown(),
            workspace_watch_join.shutdown(),
            workspace_recv_join.shutdown(),
        );

        for workspace in config.workspaces {
            let (conn, ipc_tx, ipc_rx) = ipc::init_server(&workspace).await?;

            workspace_conn_join.spawn(conn);
            workspace_watch_join.spawn(workspace::watch(workspace, ipc_tx));
            workspace_recv_join.spawn(workspace::receive(ipc_rx, LocalConfig::path()));
        }
    } 
}
