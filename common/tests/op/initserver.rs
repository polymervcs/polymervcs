use std::{path::PathBuf, process::{Child, Command}, thread::sleep, time::Duration};

use assert_cmd::prelude::*;
use assert_fs::{fixture::PathChild, TempDir,};

struct Server {
    cmd: Child,
}

impl Server {
    pub fn new(dir: &PathBuf, port: u16) -> Result<Self, Box<dyn std::error::Error>>{
        let cmd = Command::cargo_bin("server")?
            .current_dir(dir)
            .arg("--port").arg(port.to_string())
            .spawn()?;

        Ok(Self { cmd, })
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.cmd.kill().unwrap();
    }
}

pub fn init_server_and_workspace<F>(func: F) -> Result<(), Box<dyn std::error::Error>> where F: FnOnce(&PathBuf, &String) -> Result<(), Box<dyn std::error::Error>> {    
    let workspace_name = "testing";
    let server_dir = TempDir::new()?;
    let workspace_dir = TempDir::new()?;  

    let port = 3002u16;
    let email = "test@test.com";
    let password = "test";

    let _server = Server::new(&server_dir.to_path_buf(), port)?; 
   
    sleep(Duration::from_secs(1));

    let url = format!("http://127.0.0.1:{}", port.to_string());
    Command::cargo_bin("cmd")?
        .current_dir(&workspace_dir)
        .arg("register").arg(&url).arg(email).arg(password)
        .assert().success();

    Command::cargo_bin("cmd")?
        .current_dir(&workspace_dir)
        .arg("login").arg(&url).arg(email).arg(password)
        .assert().success();

    Command::cargo_bin("cmd")?
        .current_dir(&workspace_dir)
        .arg("create-workspace").arg(&url).arg("testing")
        .assert().success();

    func(&workspace_dir.child(workspace_name).to_path_buf(), &url)?;
    
    Ok(())
}