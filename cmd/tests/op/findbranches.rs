use assert_cmd::prelude::*;
use assert_fs::{fixture::PathChild, TempDir};
use std::{os::windows::process::CommandExt, process::Command, thread, time::Duration};

#[test]
fn find_branches_main() -> Result<(), Box<dyn std::error::Error>>{
    let testing_dir = "testing";
    let dir = TempDir::new()?;
    Command::cargo_bin("cmd")?
        .current_dir(&dir)
        .arg("create").arg(testing_dir)
        .assert().success();

    Command::cargo_bin("cmd")?
        .current_dir(&dir.child(testing_dir))
        .arg("find").arg("branches")
        .assert()
        .success()
        .stdout("\tmain\n");

    dir.close()?;
    Ok(())
}

#[test]
fn find_branches_child() -> Result<(), Box<dyn std::error::Error>>{
    let testing_dir = "testing";
    let dir = TempDir::new()?;
    Command::cargo_bin("cmd")?
        .current_dir(&dir)
        .arg("create").arg(testing_dir)
        .assert().success();

    Command::cargo_bin("cmd")?
        .current_dir(dir.child(testing_dir))
        .arg("branch").arg("testing")
        .assert().success();

    Command::cargo_bin("cmd")?
        .current_dir(dir.child(testing_dir))
        .arg("find").arg("branches")
        .assert()
        .success()
        .stdout("\tmain\n\tmain/testing\n");

    dir.close()?;
    Ok(())
}