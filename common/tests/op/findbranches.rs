use assert_cmd::prelude::*;
use assert_fs::{fixture::PathChild, TempDir};
use std::process::Command;

#[test]
fn find_branches_main() -> Result<(), Box<dyn std::error::Error>>{
    let dir = TempDir::new()?;
    let testing_dir = &dir.child("testing");
    Command::cargo_bin("cmd")?
        .current_dir(&dir)
        .arg("create").arg("testing")
        .assert().success();

    Command::cargo_bin("cmd")?
        .current_dir(testing_dir)
        .arg("find").arg("branches")
        .assert()
        .success()
        .stdout("\tmain\n");

    dir.close()?;
    Ok(())
}

#[test]
fn find_branches_child() -> Result<(), Box<dyn std::error::Error>>{
    let dir = TempDir::new()?;
    let testing_dir = &dir.child("testing");
    Command::cargo_bin("cmd")?
        .current_dir(&dir)
        .arg("create").arg("testing")
        .assert().success();

    Command::cargo_bin("cmd")?
        .current_dir(testing_dir)
        .arg("branch").arg("testing")
        .assert().success();

    Command::cargo_bin("cmd")?
        .current_dir(testing_dir)
        .arg("find").arg("branches")
        .assert()
        .success()
        .stdout("\tmain\n\tmain/testing\n");

    dir.close()?;
    Ok(())
}