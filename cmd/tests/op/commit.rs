use assert_cmd::prelude::*;
use assert_fs::{fixture::{FileTouch, PathChild}, TempDir};
use fake::Fake;
use std::{fs, os::windows::process::CommandExt, process::Command, thread};

#[test]
fn commit() -> Result<(), Box<dyn std::error::Error>>{
    let dir = TempDir::new()?;
    let testing_dir = &dir.child("testing");
    let test_file_path = testing_dir.child("testing.txt");
    let test_file_data = (1024..2048).fake::<String>();

    Command::cargo_bin("cmd")?
        .current_dir(&dir)
        .arg("create").arg("testing")
        .assert().success();

    fs::write(&test_file_path, &test_file_data)?;

    Command::cargo_bin("cmd")?
        .current_dir(testing_dir)
        .arg("refresh-pending")
        .assert().success();

    Command::cargo_bin("cmd")?
        .current_dir(testing_dir)
        .arg("commit").raw_arg("\"Initial (Test) Commit\"")
        .assert().success();

    assert_eq!(fs::read_to_string(&test_file_path)?, test_file_data);

    dir.close()?;
    Ok(())
}