use assert_cmd::prelude::*;
use assert_fs::{fixture::PathChild, TempDir};
use fake::Fake;
use std::{fs, os::windows::process::CommandExt, process::Command};

#[test]
fn merge() -> Result<(), Box<dyn std::error::Error>>{
    
    let dir = TempDir::new()?;
    let testing_dir = &dir.child("testing");
    
    let file_path_a = dir.child("a.txt");
    let file_data_a = (1024..2048).fake::<String>();

    Command::cargo_bin("cmd")?
        .current_dir(&dir)
        .arg("create").arg("testing")
        .assert().success();

    Command::cargo_bin("cmd")?
        .current_dir(testing_dir)
        .arg("create").arg("testing")
        .assert().success();

    fs::write(file_path_a, file_data_a)?;

    Command::cargo_bin("cmd")?
        .current_dir(testing_dir)
        .arg("refresh-pending")
        .assert().success();

    Command::cargo_bin("cmd")?
        .current_dir(testing_dir)
        .arg("commit").raw_arg("\"Commit on main\"")
        .assert().success();

    Command::cargo_bin("cmd")?
        .current_dir(testing_dir)
        .arg("branch").arg("testing")
        .assert().success();

    let file_path_b = dir.child("b.txt");
    let file_data_b = (1024..2048).fake::<String>();
    fs::write(file_path_b, file_data_b)?;

    Command::cargo_bin("cmd")?
        .current_dir(testing_dir)
        .arg("refresh-pending")
        .assert().success();

    Command::cargo_bin("cmd")?
        .current_dir(testing_dir)
        .arg("commit").raw_arg("\"Commit on testing\"")
        .assert().success();

    Command::cargo_bin("cmd")?
        .current_dir(testing_dir)
        .arg("switch").arg("main")
        .assert().success();

    Command::cargo_bin("cmd")?
        .current_dir(testing_dir)
        .arg("merge").arg("main/testing")
        .assert().success();

    Command::cargo_bin("cmd")?
        .current_dir(testing_dir)
        .arg("commit").raw_arg("\"Merge from testing\"")
        .assert().success();

    dir.close()?;
    Ok(())
}
