mod command;

mod watchers;   

use std::{io::Error, sync::mpsc};

use clap::Parser;
use common::{ipc, localconfig::localconfig::{self, LocalConfig}, pvcserror::PVCSError};
use notify::{event::ModifyKind, recommended_watcher, EventKind, RecursiveMode, Watcher};
use remoc::chmux::ChMuxError;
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

    println!("Initial workspace watching setup");
    reload_config(&mut workspace_conn_join, &mut workspace_watch_join, &mut workspace_recv_join).await?;  

    println!("Watching PolymerVCS config file {:?}", &LocalConfig::path());
    let (local_config_tx, local_config_rx) = mpsc::channel();
    let mut config_watcher = recommended_watcher(local_config_tx)?;
    localconfig::LocalConfig::ensure_exists(&LocalConfig::path())?;
    config_watcher.watch(&LocalConfig::path(), RecursiveMode::NonRecursive)?;

    for config_event in local_config_rx {
        let config_event = config_event?;

        let EventKind::Modify(modify) = config_event.kind else {
            continue;
        };

        let ModifyKind::Data(_) = modify else {
            continue;  
        };

        println!("PolymerVCS config change detected");
        reload_config(&mut workspace_conn_join, &mut workspace_watch_join, &mut workspace_recv_join).await?;  
    }

    Ok(()) 
}

async fn reload_config(
    workspace_conn_join: &mut JoinSet<Result<(), ChMuxError<Error, Error>>>,
    workspace_watch_join: &mut JoinSet<Result<(), PVCSError>>,
    workspace_recv_join: &mut JoinSet<()>,
) -> Result<(), PVCSError> {
        let config = match localconfig::LocalConfig::read(&LocalConfig::path()) {
            Ok(config) => config,
            Err(err) => return Err(err),
        };
        
        println!("Unwatching All Workspaces");
        join!(
            workspace_conn_join.shutdown(),
            workspace_watch_join.shutdown(),
            workspace_recv_join.shutdown(),
        );

        println!("Rewatching All Workspaces");
        for workspace in config.workspaces {
            println!("Rewatching {:?}", &workspace.as_os_str());
            let (conn, ipc_tx, ipc_rx) = ipc::init_server(&workspace).await?;

            workspace_conn_join.spawn(conn);
            workspace_watch_join.spawn(workspace::watch(workspace, ipc_tx));
            workspace_recv_join.spawn(workspace::receive(ipc_rx, LocalConfig::path()));
        }

        Ok(())
}
