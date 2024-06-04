use assert_cmd::prelude::*;
use assert_fs::{assert::PathAssert, fixture::PathChild, TempDir};
use predicates::path::exists;
use std::process::Command;

#[test]
fn create() -> Result<(), Box<dyn std::error::Error>>{
    let testing_dir = "testing";
    let dir = TempDir::new()?;
    let mut cmd = Command::cargo_bin("cmd")?;
    cmd.current_dir(&dir)
        .arg("create").arg(testing_dir)
        .assert().success();

    dir.child(testing_dir).assert(exists());
    dir.child(testing_dir).child("vc.db").assert(exists());

    dir.close()?;
    Ok(())
}