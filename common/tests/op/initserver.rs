use std::{path::PathBuf, thread::sleep, time::Duration};

use assert_fs::{fixture::{ChildPath, PathChild}, TempDir,};
use duct::{cmd, Handle};

struct Server {
    cmd: Handle,
}

impl Server {
    pub fn new(dir: &PathBuf, port: u16) -> Result<Self, Box<dyn std::error::Error>>{
        let cmd = cmd!("server", "--port", port.to_string())
            .dir(dir)
            .start()?;

        Ok(Self { cmd, })
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.cmd.kill().unwrap();
    }
}

pub fn init_server_and_workspace<F>(func: F) -> Result<(), Box<dyn std::error::Error>> where F: FnOnce(&ChildPath, &String) -> Result<(), Box<dyn std::error::Error>> {    
    let workspace_name = "testing";
    let server_dir = TempDir::new()?;
    let workspace_dir = TempDir::new()?;  

    let port = 3000u16;
    let email = "test@test.com";
    let password = "test";
    let url = format!("http://127.0.0.1:{}", port.to_string());

    println!("server_dir: {:#?}", server_dir.canonicalize().unwrap());
    println!("workspace_dir: {:#?}", workspace_dir.canonicalize().unwrap());

    println!("Creating Server");    
    let _server = Server::new(&server_dir.to_path_buf(), port)?; 
   
    sleep(Duration::from_secs(1));
   
    println!("Registering");    
    cmd!("cmd", "register", &url, email, password)
        .dir(&workspace_dir.path())
        .run()?;

    println!("Signing In");    
    cmd!("cmd", "signin", &url, email, password)
        .dir(&workspace_dir.path())
        .run()?;

    println!("Creating Workspace");
    cmd!("cmd", "create-workspace", &url, workspace_name)
        .dir(&workspace_dir.path())
        .run()?;

    println!("Running Test");
    func(&workspace_dir.child(workspace_name), &url)?;
    
    Ok(())
}