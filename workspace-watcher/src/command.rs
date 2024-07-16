use std::env;

use clap::{Parser, Subcommand};
use common::pvcserror::PVCSError;
use service_manager::*;

#[derive(Parser)]
#[command(version, about, long_about = None)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Option<Command>,
}

#[derive(Subcommand)]
pub enum Command {
    Install,
    Uninstall,
    Start,
    Stop,
}

pub fn run(command: &Command) -> Result<(), PVCSError>  {
    let manager = <dyn ServiceManager>::native()
        .expect("Failed to detect service management platform");

    let label: ServiceLabel = "workspace-watcher".parse().unwrap();

    match command {
        Command::Install => {
            manager.install(ServiceInstallCtx {
                label: label.clone(),
                program: env::current_exe()?,
                args: vec![],
                contents: None,
                username: None, 
                working_directory: None,
                environment: None,
                autostart: true,
            }).expect("Failed to install");
        },
        Command::Uninstall => {
            manager.uninstall(ServiceUninstallCtx {
                label: label.clone()
            }).expect("Failed to stop");
        },
        Command::Start => {
            manager.start(ServiceStartCtx {
                label: label.clone(),
            }).expect("Failed to start");
        },
        Command::Stop => {
            manager.stop(ServiceStopCtx {
                label: label.clone()
            }).expect("Failed to stop");
        },
    }

    Ok(())
}
