use assert_cmd::prelude::*;
use std::process::Command;

use super::initserver::init_server;

#[test]
fn create_workspace() -> Result<(), Box<dyn std::error::Error>>{
    init_server(move |local_workspace_dir| {
        Command::cargo_bin("cmd")?
            .current_dir(&local_workspace_dir)
            .arg("create-workspace").arg("http://127.0.0.1::3000").arg("testing")
            .assert().success();

        Ok(())
    })
}
