use std::{process::Command, thread::sleep, time::Duration};

use assert_cmd::{assert::OutputAssertExt, cargo::CommandCargoExt};
use tempfile::TempDir;
use url::Url;

pub fn init_server<F>(func: F) -> Result<(), Box<dyn std::error::Error>> where F: FnOnce(&TempDir, &String) -> Result<(), Box<dyn std::error::Error>> {
    let server_dir = TempDir::new()?;
    let local_workspace_dir = TempDir::new()?;

    let url = "http://127.0.0.1:3000".to_owned();
    let email = "test@test.com";
    let password = "test";

    let mut server = Command::cargo_bin("server")?
        .current_dir(&server_dir)
        .spawn()?;

    Command::cargo_bin("cmd")?
        .current_dir(&local_workspace_dir)
        .arg("register").arg(&url).arg(email).arg(password)
        .assert().success();

    Command::cargo_bin("cmd")?
        .current_dir(&local_workspace_dir)
        .arg("login").arg(&url).arg(email).arg(password)
        .assert().success();

    func(&local_workspace_dir, &url)?;

    local_workspace_dir.close()?;
    server.kill()?;
    server_dir.close()?;
    Ok(())
}