use assert_cmd::prelude::*;
use std::process::Command;

use super::initserver::init_server_and_workspace;

#[test]
fn find_branches_main() -> Result<(), Box<dyn std::error::Error>>{
    init_server_and_workspace(move |local_workspace_dir, url| {
        Command::cargo_bin("cmd")?
            .current_dir(local_workspace_dir)
            .arg("find").arg("branches")
            .assert()
            .success()
            .stdout("\tmain\n");
        
        Ok(())
    })
}

#[test]
fn find_branches_child() -> Result<(), Box<dyn std::error::Error>>{
    init_server_and_workspace(move |local_workspace_dir, url| {
        Command::cargo_bin("cmd")?
            .current_dir(local_workspace_dir)
            .arg("branch").arg("testing")
            .assert().success();

        Command::cargo_bin("cmd")?
            .current_dir(local_workspace_dir)
            .arg("find").arg("branches")
            .assert()
            .success()
            .stdout("\tmain\n\tmain/testing\n");
        
        Ok(())
    })
}