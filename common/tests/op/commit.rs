use assert_fs::fixture::PathChild;
use duct::cmd;
use fake::Fake;
use std::fs;

use super::initserver::init_server_and_workspace;

#[test]
fn commit_main() -> Result<(), Box<dyn std::error::Error>>{
    init_server_and_workspace(|local_workspace_dir, _url| {
        let test_file_path = local_workspace_dir.child("testing.txt");
        let test_file_data = (1024..2048).fake::<String>();

        fs::write(&test_file_path, &test_file_data)?;

        cmd!("cmd", "refresh-pending")
            .dir(local_workspace_dir.to_path_buf())
            .run()?;

        cmd!("cmd", "commit", "Initial Commit")
            .dir(local_workspace_dir.to_path_buf())
            .run()?;

        Ok(())
    })
}

#[test]
fn commit_to_branch_off_main() -> Result<(), Box<dyn std::error::Error>>{
    init_server_and_workspace(|local_workspace_dir, _url| {
        cmd!("cmd", "branch", "testing")
            .dir(local_workspace_dir.to_path_buf())
            .run()?;
        
        let test_file_path = local_workspace_dir.child("testing.txt");
        let test_file_data = (1024..2048).fake::<String>();

        fs::write(&test_file_path, &test_file_data)?;

        cmd!("cmd", "refresh-pending")
            .dir(local_workspace_dir.to_path_buf())
            .run()?;

        cmd!("cmd", "commit", "Commit to testing branch")
            .dir(local_workspace_dir.to_path_buf())
            .run()?;

        Ok(())
    })
}