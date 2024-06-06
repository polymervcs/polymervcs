use assert_cmd::prelude::*;
use assert_fs::{fixture::{FileTouch, PathChild}, TempDir};
use fake::Fake;
use std::{fs, os::windows::process::CommandExt, process::Command, thread};

#[test]
fn commit() -> Result<(), Box<dyn std::error::Error>>{
    let testing_dir = "testing";
    let test_file_path = "test_commit_file.bin";
    let test_file_data = (1024..2048).fake::<String>();
    
    let dir = TempDir::new()?;
    Command::cargo_bin("cmd")?
        .current_dir(&dir)
        .arg("create").arg(testing_dir)
        .assert().success();

    dir.child(test_file_path).touch().unwrap();
    fs::write(test_file_path, &test_file_data)?;

    Command::cargo_bin("cmd")?
        .current_dir(&dir.child(testing_dir))
        .arg("refresh-pending")
        .assert().success();

    Command::cargo_bin("cmd")?
        .current_dir(&dir.child(testing_dir))
        .arg("commit").raw_arg("\"Initial (Test) Commit\"")
        .assert().success();

    assert_eq!(fs::read_to_string(test_file_path)?, test_file_data);

    dir.close()?;
    Ok(())
}