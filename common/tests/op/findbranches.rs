use duct::cmd;

use super::initserver::init_server_and_workspace;

#[test]
fn find_branches_main() -> Result<(), Box<dyn std::error::Error>>{
    init_server_and_workspace(|local_workspace_dir, _url| {        
        let stdout = cmd!("cmd", "find", "branches")
            .dir(local_workspace_dir.to_path_buf())
            .read()?;

        assert_eq!(stdout, "\tmain");
        Ok(())
    })
}

#[test]
fn find_branches_child() -> Result<(), Box<dyn std::error::Error>>{
    init_server_and_workspace(move |local_workspace_dir, url| {
        cmd!("cmd", "branch", "testing")
            .dir(local_workspace_dir.to_path_buf())
            .run()?;

        let stdout = cmd!("cmd", "find", "branches")
            .dir(local_workspace_dir.to_path_buf())
            .read()?;

        println!("{}", stdout);
        assert_eq!(stdout, "\tmain\n\tmain/testing\n");        
        Ok(())
    })
}