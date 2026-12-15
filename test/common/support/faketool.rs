//! `FakeTool`, a stand-in for an external merge or diff tool: a shell script outside Windows and a `.cmd` file on
//! Windows, run as a `Custom` tool, whose first argument picks what it does. Outside Windows it also records the
//! arguments it got.
//!
//! ```
//! use common::{localconfig::mergetool::MergeToolFiles, testing::FakeTool};
//!
//! # async fn example(files: &MergeToolFiles<'_>) -> Result<(), anyhow::Error> {
//! let tool = FakeTool::new().await?;
//! tool.merge("write \"$MERGED\"", files).await?;
//! # Ok(())
//! # }
//! ```

use std::{fs, path::PathBuf};

use tempfile::TempDir;
use tokio::{
    process::Child,
    sync::{RwLock, RwLockReadGuard},
};

use crate::localconfig::{
    difftool::{DiffTool, DiffToolFiles},
    mergetool::{MergeTool, MergeToolFiles},
};

/// Held to write a fake tool, and to run one. Outside Windows, a file can't be run while any process has it open
/// for writing ("Text file busy"), and a process started by another thread while the script is being written gets a
/// copy of its handle, which it keeps until it has started its own program. Under nextest each test is a process of
/// its own, so this only matters under `cargo test`.
static WRITING: RwLock<()> = RwLock::const_new(());

/// A fake tool in a folder with a space in its name. What it does is picked by its first argument:
///
/// - `record`: nothing more (outside Windows every mode first records its arguments)
/// - `write`: writes `merged by the tool` to the file given as its second argument
/// - `write-and-fail`: the same, then exits with 3
/// - `join`: writes the contents of the files given as its second, third and fourth arguments, one after another, to
///   the file given as its fifth, so what a merge tool was given shows in its result
/// - `close`: nothing, as if closed without saving
/// - `close-and-fail`: nothing, then exits with 2
/// - `delete`: deletes the file given as its second argument
/// - outside Windows only:
///   - `write-same-time`: writes `merged by the tool` to the second argument's file, keeping its modification time,
///     as a save within one tick of the file system's clock would
///   - `same-content-new-time`: writes the second argument's file over with what's already in it, then sets its
///     modification time to 2000-01-01, so it differs from the time it had
///   - `same-content-same-time`: writes it over with what's already in it, keeping its modification time, as a save
///     within one tick of the file system's clock would
///   - `wait`: waits until the file given as its second argument exists
pub struct FakeTool {
    dir: TempDir,
    program: PathBuf,
}

impl FakeTool {
    pub async fn new() -> Result<FakeTool, anyhow::Error> {
        let _writing = WRITING.write().await;
        FakeTool::write()
    }

    #[cfg(not(windows))]
    fn write() -> Result<FakeTool, anyhow::Error> {
        use std::os::unix::fs::PermissionsExt;

        let dir = TempDir::new()?;
        let program = dir.path().join("My Tools").join("fake tool");
        let record = dir.path().join("arguments");
        let record = record.to_str().unwrap();
        assert!(!record.contains('\''));
        fs::create_dir(program.parent().unwrap())?;
        fs::write(&program, format!(r#"#!/bin/sh
printf '%s\0' "$@" > '{record}'
case "$1" in
    record) ;;
    write) printf 'merged by the tool' > "$2" ;;
    write-and-fail) printf 'merged by the tool' > "$2"; exit 3 ;;
    join) cat "$2" "$3" "$4" > "$5" ;;
    close) ;;
    close-and-fail) exit 2 ;;
    delete) rm "$2" ;;
    write-same-time) cp -p "$2" "$2.before"; printf 'merged by the tool' > "$2"; touch -r "$2.before" "$2" ;;
    same-content-new-time) cp "$2" "$2.before"; cat "$2.before" > "$2"; touch -t 200001010000 "$2" ;;
    same-content-same-time) cp -p "$2" "$2.before"; cat "$2.before" > "$2"; touch -r "$2.before" "$2" ;;
    wait) while [ ! -e "$2" ]; do sleep 0.01; done ;;
    *) exit 9 ;;
esac
"#))?;
        fs::set_permissions(&program, fs::Permissions::from_mode(0o755))?;
        Ok(FakeTool { dir, program })
    }

    #[cfg(windows)]
    fn write() -> Result<FakeTool, anyhow::Error> {
        let dir = TempDir::new()?;
        let program = dir.path().join("My Tools").join("fake tool.cmd");
        fs::create_dir(program.parent().unwrap())?;
        fs::write(&program, concat!(
            "@echo off\r\n",
            "if \"%~1\"==\"record\" exit /b 0\r\n",
            "if \"%~1\"==\"write\" (echo merged by the tool> \"%~2\"& exit /b 0)\r\n",
            "if \"%~1\"==\"write-and-fail\" (echo merged by the tool> \"%~2\"& exit /b 3)\r\n",
            "if \"%~1\"==\"join\" (copy /b /y \"%~2\"+\"%~3\"+\"%~4\" \"%~5\" >nul& exit /b 0)\r\n",
            "if \"%~1\"==\"close\" exit /b 0\r\n",
            "if \"%~1\"==\"close-and-fail\" exit /b 2\r\n",
            "if \"%~1\"==\"delete\" (del \"%~2\"& exit /b 0)\r\n",
            "exit /b 9\r\n",
        ))?;
        Ok(FakeTool { dir, program })
    }

    /// A command running the fake tool with `args` after it
    pub fn command(&self, args: &str) -> String {
        format!("\"{}\" {args}", self.program.display())
    }

    /// A `Custom` merge tool running the fake tool with `args` after it, to set in the local config. While anything
    /// runs it, hold [`FakeTool::running`].
    pub fn merge_tool(&self, args: &str) -> MergeTool {
        MergeTool::Custom { exec: self.command(args) }
    }

    /// Held while the fake tool runs, so no other fake tool is being written then (see [`WRITING`]).
    pub async fn running(&self) -> RwLockReadGuard<'static, ()> {
        WRITING.read().await
    }

    /// `MergeTool::merge` with the fake tool given `args`
    pub async fn merge(&self, args: &str, files: &MergeToolFiles<'_>) -> Result<(), anyhow::Error> {
        let _running = self.running().await;
        self.merge_tool(args).merge(files).await
    }

    /// `DiffTool::open` with the fake tool given `args`
    pub async fn open(&self, args: &str, files: &DiffToolFiles<'_>) -> Result<Child, anyhow::Error> {
        let _running = self.running().await;
        DiffTool::Custom { exec: self.command(args) }.open(files)
    }

    /// The arguments the fake tool got the last time it ran, or `None` if it never ran
    #[cfg(not(windows))]
    pub fn arguments(&self) -> Result<Option<Vec<String>>, anyhow::Error> {
        let bytes = match fs::read(self.dir.path().join("arguments")) {
            Ok(bytes) => bytes,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(err) => return Err(err.into()),
        };
        let text = String::from_utf8(bytes)?;
        let mut arguments: Vec<String> = text.split('\0').map(str::to_string).collect();
        assert_eq!(arguments.pop().as_deref(), Some(""));
        Ok(Some(arguments))
    }
}
