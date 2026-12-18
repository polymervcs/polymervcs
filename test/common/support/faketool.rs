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
    /// Held so the folder lives as long as the tool; outside Windows it is also where the arguments are recorded.
    #[cfg_attr(windows, expect(dead_code, reason = "only read outside Windows; held to keep the TempDir alive"))]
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
    #[must_use]
    pub fn command(&self, args: &str) -> String {
        format!("\"{}\" {args}", self.program.display())
    }

    /// A `Custom` merge tool running the fake tool with `args` after it, to set in the local config. While anything
    /// runs it, hold [`FakeTool::running`].
    #[must_use]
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

/// A fake program in [`FakePrograms`]
#[cfg(not(windows))]
#[derive(Debug, Clone, Copy)]
pub enum FakeProgram<'a> {
    /// A program with this name that records its arguments, then writes `saved by <name>` to the file given after
    /// `--output`, or else as its last argument, as a merge tool saving its output would
    Saves(&'a str),
    /// A file with this name that isn't executable, so starting it fails with `PermissionDenied`
    CantRun(&'a str),
}

/// The name of the variable holding the folder of fake programs, set only in a test run again by
/// [`FakePrograms::on_path`]
#[cfg(not(windows))]
const FAKE_PROGRAMS_VAR: &str = "PVCS_TEST_FAKE_PROGRAMS";

/// Fake programs that the tools run by name (Beyond Compare's `bcomp` and `bcompare`, Meld's `meld`) find instead of
/// the real ones, which may be installed. Outside Windows only, where they're shell scripts.
///
/// Changing this process's `PATH` would race with every other thread, so [`FakePrograms::on_path`] runs the test
/// again, alone, in a process of its own whose `PATH` is only the programs' folder, and the test's checks run there:
///
/// ```no_run
/// use common::{localconfig::mergetool::{MergeTool, MergeToolFiles}, testing::faketool::{FakePrograms, FakeProgram}};
///
/// # async fn example(files: &MergeToolFiles<'_>) -> Result<(), anyhow::Error> {
/// // In a test named `tools::meld_is_run`
/// let Some(programs) = FakePrograms::on_path(&[FakeProgram::Saves("meld")], concat!(module_path!(), "::meld_is_run")).await? else {
///     return Ok(()); // It ran, and passed, in its own process
/// };
/// MergeTool::Meld.merge(files).await?;
/// assert!(programs.arguments("meld")?.is_some());
/// # Ok(())
/// # }
/// ```
#[cfg(not(windows))]
pub struct FakePrograms {
    dir: PathBuf,
}

#[cfg(not(windows))]
impl FakePrograms {
    /// In the test run again, the fake programs on `PATH`. Otherwise `None`, once the test named `test` has been run
    /// again with `programs` on `PATH` and passed. `test` is its whole path with the test binary's crate first, as
    /// `concat!(module_path!(), "::<test function>")` gives it.
    pub async fn on_path(programs: &[FakeProgram<'_>], test: &str) -> Result<Option<FakePrograms>, anyhow::Error> {
        if let Some(dir) = std::env::var_os(FAKE_PROGRAMS_VAR) {
            return Ok(Some(FakePrograms { dir: PathBuf::from(dir) }));
        }

        let dir = TempDir::new()?;
        {
            let _writing = WRITING.write().await;
            for &program in programs {
                FakePrograms::write(dir.path(), program)?;
            }
        }

        // Without the test binary's crate, which libtest's names leave out
        let (_, name) = test.split_once("::").ok_or_else(|| anyhow::anyhow!("{test} isn't a test's whole path"))?;
        let output = tokio::process::Command::new(std::env::current_exe()?)
            .args([name, "--exact", "--nocapture", "--test-threads=1"])
            .env("PATH", dir.path())
            .env(FAKE_PROGRAMS_VAR, dir.path())
            .output()
            .await?;
        let stdout = String::from_utf8_lossy(&output.stdout);
        anyhow::ensure!(
            output.status.success() && stdout.contains("test result: ok. 1 passed"),
            "{name} with fake programs on PATH didn't pass ({}):\n{stdout}\n{}",
            output.status,
            String::from_utf8_lossy(&output.stderr),
        );
        Ok(None)
    }

    fn write(dir: &std::path::Path, program: FakeProgram<'_>) -> Result<(), anyhow::Error> {
        use std::os::unix::fs::PermissionsExt;

        let (name, mode) = match program {
            FakeProgram::Saves(name) => (name, 0o755),
            FakeProgram::CantRun(name) => (name, 0o644),
        };
        let record = dir.join(format!("{name}.arguments"));
        let record = record.to_str().unwrap();
        assert!(!record.contains('\'') && !name.contains('\''));
        // Only the shell's own commands: `PATH` holds nothing else
        let path = dir.join(name);
        fs::write(&path, format!(r#"#!/bin/sh
printf '%s\0' "$@" > '{record}'
previous=
for argument; do
    [ "$previous" = --output ] && output=$argument
    previous=$argument
done
printf 'saved by {name}' > "${{output:-$argument}}"
"#))?;
        fs::set_permissions(&path, fs::Permissions::from_mode(mode))?;
        Ok(())
    }

    /// The arguments the program named `name` got the last time it ran, or `None` if it never ran
    pub fn arguments(&self, name: &str) -> Result<Option<Vec<String>>, anyhow::Error> {
        let bytes = match fs::read(self.dir.join(format!("{name}.arguments"))) {
            Ok(bytes) => bytes,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(err) => return Err(err.into()),
        };
        let mut arguments: Vec<String> = String::from_utf8(bytes)?.split('\0').map(str::to_string).collect();
        assert_eq!(arguments.pop().as_deref(), Some(""));
        Ok(Some(arguments))
    }

    /// Forgets what the programs got, so a later run can be told apart
    pub fn clear(&self) -> Result<(), anyhow::Error> {
        for entry in fs::read_dir(&self.dir)? {
            let path = entry?.path();
            if path.extension().is_some_and(|extension| extension == "arguments") {
                fs::remove_file(path)?;
            }
        }
        Ok(())
    }
}
