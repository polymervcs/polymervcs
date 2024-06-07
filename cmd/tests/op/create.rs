use assert_cmd::prelude::*;
use assert_fs::{assert::PathAssert, fixture::PathChild, TempDir};
use predicates::path::exists;
use std::process::Command;

#[test]
fn create() -> Result<(), Box<dyn std::error::Error>>{
    let dir = TempDir::new()?;
    let testing_dir = dir.child("testing");

    Command::cargo_bin("cmd")?
        .current_dir(&dir)
        .arg("create").arg("testing")
        .assert().success();

    testing_dir.assert(exists());
    testing_dir.child("vc.db").assert(exists());

    dir.close()?;
    Ok(())
}
