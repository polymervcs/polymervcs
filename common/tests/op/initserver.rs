use std::{path::PathBuf, process::{Child, Command}, thread::sleep, time::Duration};

use assert_cmd::{assert::OutputAssertExt, cargo::CommandCargoExt};
use tempfile::TempDir;

struct Dirs {
    pub server: TempDir,
    pub local_workspace: TempDir,
}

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

pub fn init_server<F>(func: F) -> Result<(), Box<dyn std::error::Error>> where F: FnOnce(&TempDir, &String) -> Result<(), Box<dyn std::error::Error>> {    
    let dirs = Dirs {
        server: tempfile::Builder::new().rand_bytes(32).tempdir()?,
        local_workspace: tempfile::Builder::new().rand_bytes(32).tempdir()?,
    };    

    let port = 3002u16;
    let email = "test@test.com";
    let password = "test";

    let _server = Server::new(&dirs.server.into_path(), port)?; 
   
    sleep(Duration::from_secs(1));

    let url = format!("http://127.0.0.1:{}", port.to_string());
    Command::cargo_bin("cmd")?
        .current_dir(&dirs.local_workspace)
        .arg("register").arg(&url).arg(email).arg(password)
        .assert().success();

    Command::cargo_bin("cmd")?
        .current_dir(&dirs.local_workspace)
        .arg("login").arg(&url).arg(email).arg(password)
        .assert().success();

    func(&dirs.local_workspace, &url)?;
    
    Ok(())
}