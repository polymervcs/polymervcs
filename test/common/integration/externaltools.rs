//! `MergeTool::merge` and `DiffTool::open` running a `Custom` tool: a fake tool, a shell script outside Windows and a
//! `.cmd` file on Windows, whose first argument picks what it does. Outside Windows it also records the arguments it
//! got, to check how `$OLD`, `$NEW`, `$WORKSPACE`, `$ANCESTOR`, `$INCOMING` and `$MERGED` are replaced. Commands that
//! are refused before anything runs are in `toolcommands.rs`.

use std::{
    fs,
    path::{Path, PathBuf},
};

use common::localconfig::{
    difftool::{DiffTool, DiffToolFiles},
    mergetool::{MergeTool, MergeToolFiles},
};
use tempfile::TempDir;
use tokio::{process::Child, sync::RwLock};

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
struct FakeTool {
    _dir: TempDir,
    program: PathBuf,
}

impl FakeTool {
    async fn new() -> Result<FakeTool, anyhow::Error> {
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
        Ok(FakeTool { _dir: dir, program })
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
            "if \"%~1\"==\"close\" exit /b 0\r\n",
            "if \"%~1\"==\"close-and-fail\" exit /b 2\r\n",
            "if \"%~1\"==\"delete\" (del \"%~2\"& exit /b 0)\r\n",
            "exit /b 9\r\n",
        ))?;
        Ok(FakeTool { _dir: dir, program })
    }

    /// A command running the fake tool with `args` after it
    fn command(&self, args: &str) -> String {
        format!("\"{}\" {args}", self.program.display())
    }

    /// `MergeTool::merge` with the fake tool given `args`
    async fn merge(&self, args: &str, files: &MergeToolFiles<'_>) -> Result<(), anyhow::Error> {
        let _running = WRITING.read().await;
        MergeTool::Custom { exec: self.command(args) }.merge(files).await
    }

    /// `DiffTool::open` with the fake tool given `args`
    async fn open(&self, args: &str, files: &DiffToolFiles<'_>) -> Result<Child, anyhow::Error> {
        let _running = WRITING.read().await;
        DiffTool::Custom { exec: self.command(args) }.open(files)
    }

    /// The arguments the fake tool got the last time it ran, or `None` if it never ran
    #[cfg(not(windows))]
    fn arguments(&self) -> Result<Option<Vec<String>>, anyhow::Error> {
        let bytes = match fs::read(self._dir.path().join("arguments")) {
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

/// The four files of a merge, as `client::merge` makes them: each side in its own folder, under one with a space in
/// its name, all with the file's own name. The merged file's folder is made, the file isn't.
struct Merge {
    _dir: TempDir,
    workspace: PathBuf,
    ancestor: PathBuf,
    incoming: PathBuf,
    merged: PathBuf,
}

impl Merge {
    fn new() -> Result<Merge, anyhow::Error> {
        Merge::of_file("a b.txt")
    }

    fn of_file(file_name: &str) -> Result<Merge, anyhow::Error> {
        let dir = TempDir::new()?;
        let [workspace, ancestor, incoming, merged] = ["workspace", "ancestor", "incoming", "merged"]
            .map(|side| dir.path().join("merge files").join(side).join(file_name));
        for (file, content) in [(&workspace, Some("workspace")), (&ancestor, Some("ancestor")), (&incoming, Some("incoming")), (&merged, None)] {
            fs::create_dir_all(file.parent().unwrap())?;
            if let Some(content) = content {
                fs::write(file, content)?;
            }
        }
        Ok(Merge { _dir: dir, workspace, ancestor, incoming, merged })
    }

    fn files(&self) -> MergeToolFiles<'_> {
        MergeToolFiles {
            workspace: &self.workspace,
            workspace_title: "a b.txt (workspace, main)",
            ancestor: &self.ancestor,
            ancestor_title: "a b.txt (ancestor)",
            incoming: &self.incoming,
            incoming_title: "a b.txt (incoming, main/feature)",
            merged: &self.merged,
        }
    }

    fn merged(&self) -> Result<String, anyhow::Error> {
        Ok(fs::read_to_string(&self.merged)?)
    }
}

/// What `ExitStatus` shows for an exit code
fn exit_status(code: i32) -> String {
    if cfg!(windows) { format!("exit code: {code}") } else { format!("exit status: {code}") }
}

/// Two files to compare, with the file's name in folders with spaces in their names, as `client::diff` makes the old
/// one and as a workspace's might be
fn diff_files(dir: &Path, file_name: &str) -> Result<(PathBuf, PathBuf), anyhow::Error> {
    let old = dir.join("diff files").join("old").join(file_name);
    let new = dir.join("My Workspace").join(file_name);
    for (file, content) in [(&old, "old"), (&new, "new")] {
        fs::create_dir_all(file.parent().unwrap())?;
        fs::write(file, content)?;
    }
    Ok((old, new))
}

mod merge {
    use super::*;

    #[tokio::test]
    async fn a_saved_result_is_a_merge() -> Result<(), anyhow::Error> {
        let tool = FakeTool::new().await?;
        let merge = Merge::new()?;
        tool.merge("write \"$MERGED\"", &merge.files()).await?;
        assert_eq!(merge.merged()?.trim_end(), "merged by the tool");
        Ok(())
    }

    // Some tools' exit codes describe the files (Beyond Compare's say whether they differ), so a saved result is a
    // merge whatever the tool exits with
    #[tokio::test]
    async fn a_saved_result_is_a_merge_whatever_the_exit_code() -> Result<(), anyhow::Error> {
        let tool = FakeTool::new().await?;
        let merge = Merge::new()?;
        tool.merge("write-and-fail \"$MERGED\"", &merge.files()).await?;
        assert_eq!(merge.merged()?.trim_end(), "merged by the tool");
        Ok(())
    }

    // The merged file starts as a copy of the workspace's, so it's what's left when the tool saves nothing
    #[tokio::test]
    async fn closing_without_saving_is_an_error() -> Result<(), anyhow::Error> {
        let tool = FakeTool::new().await?;
        let merge = Merge::new()?;
        let err = tool.merge("close \"$MERGED\"", &merge.files()).await.unwrap_err();
        assert_eq!(err.to_string(), format!("The merge tool closed without saving ({})", exit_status(0)));
        assert_eq!(merge.merged()?, "workspace");
        Ok(())
    }

    #[tokio::test]
    async fn closing_without_saving_says_what_the_tool_exited_with() -> Result<(), anyhow::Error> {
        let tool = FakeTool::new().await?;
        let merge = Merge::new()?;
        let err = tool.merge("close-and-fail \"$MERGED\"", &merge.files()).await.unwrap_err();
        assert_eq!(err.to_string(), format!("The merge tool closed without saving ({})", exit_status(2)));
        Ok(())
    }

    #[tokio::test]
    async fn deleting_the_merged_file_is_not_saving() -> Result<(), anyhow::Error> {
        let tool = FakeTool::new().await?;
        let merge = Merge::new()?;
        let err = tool.merge("delete \"$MERGED\"", &merge.files()).await.unwrap_err();
        assert_eq!(err.to_string(), format!("The merge tool closed without saving ({})", exit_status(0)));
        assert!(!merge.merged.exists());
        Ok(())
    }

    // Saving the workspace's side unchanged is a resolution too, so a write that leaves the content as it was counts
    // as long as the file's modification time changes
    #[cfg(not(windows))]
    #[tokio::test]
    async fn saving_the_same_content_is_a_merge() -> Result<(), anyhow::Error> {
        let tool = FakeTool::new().await?;
        let merge = Merge::new()?;
        tool.merge("same-content-new-time \"$MERGED\"", &merge.files()).await?;
        assert_eq!(merge.merged()?, "workspace");
        Ok(())
    }

    // A save within one tick of the file system's clock (a few milliseconds on Linux, 2 seconds on FAT) can leave the
    // modification time as it was, so the content is compared too
    #[cfg(not(windows))]
    #[tokio::test]
    async fn a_save_within_one_tick_is_seen_by_its_content() -> Result<(), anyhow::Error> {
        let tool = FakeTool::new().await?;
        let merge = Merge::new()?;
        tool.merge("write-same-time \"$MERGED\"", &merge.files()).await?;
        assert_eq!(merge.merged()?, "merged by the tool");
        Ok(())
    }

    // A save of the same content within one tick leaves the file as it was, so it can't be told from not saving. Only a tool that saves without anyone
    // looking at it could be that fast.
    #[cfg(not(windows))]
    #[tokio::test]
    async fn saving_the_same_content_within_one_tick_is_not_saving() -> Result<(), anyhow::Error> {
        let tool = FakeTool::new().await?;
        let merge = Merge::new()?;
        let err = tool.merge("same-content-same-time \"$MERGED\"", &merge.files()).await.unwrap_err();
        assert_eq!(err.to_string(), format!("The merge tool closed without saving ({})", exit_status(0)));
        Ok(())
    }

    #[tokio::test]
    async fn a_tool_that_isnt_there_is_an_error() -> Result<(), anyhow::Error> {
        let dir = TempDir::new()?;
        let program = dir.path().join("no such tool");
        let merge = Merge::new()?;
        let tool = MergeTool::Custom { exec: format!("\"{}\" \"$MERGED\"", program.display()) };
        let err = tool.merge(&merge.files()).await.unwrap_err();
        assert_eq!(err.to_string(), format!("Couldn't run merge tool {}", program.display()));
        assert_eq!(err.root_cause().downcast_ref::<std::io::Error>().map(std::io::Error::kind), Some(std::io::ErrorKind::NotFound));
        Ok(())
    }

    #[cfg(not(windows))]
    #[tokio::test]
    async fn the_tool_doesnt_run_without_a_workspace_file() -> Result<(), anyhow::Error> {
        let tool = FakeTool::new().await?;
        let merge = Merge::new()?;
        fs::remove_file(&merge.workspace)?;
        tool.merge("write \"$MERGED\"", &merge.files()).await.unwrap_err();
        assert_eq!(tool.arguments()?, None);
        assert!(!merge.merged.exists());
        Ok(())
    }
}

mod diff {
    use super::*;

    #[tokio::test]
    async fn the_tool_is_started() -> Result<(), anyhow::Error> {
        let tool = FakeTool::new().await?;
        let dir = TempDir::new()?;
        let (old, new) = diff_files(dir.path(), "a b.txt")?;
        let files = DiffToolFiles { old: &old, old_title: "old", new: &new, new_title: "new" };
        let status = tool.open("close-and-fail \"$OLD\" \"$NEW\"", &files).await?.wait().await?;
        assert_eq!(status.code(), Some(2));
        Ok(())
    }

    #[cfg(not(windows))]
    #[tokio::test]
    async fn open_doesnt_wait_for_the_tool_to_close() -> Result<(), anyhow::Error> {
        let tool = FakeTool::new().await?;
        let dir = TempDir::new()?;
        let (old, new) = diff_files(dir.path(), "a b.txt")?;
        let files = DiffToolFiles { old: &old, old_title: "old", new: &new, new_title: "new" };
        let closed = dir.path().join("closed");
        let mut child = tool.open(&format!("wait \"{}\"", closed.display()), &files).await?;
        assert!(child.try_wait()?.is_none());
        fs::write(&closed, "")?;
        let status = tokio::time::timeout(std::time::Duration::from_secs(30), child.wait()).await??;
        assert!(status.success());
        Ok(())
    }

    #[test]
    fn a_tool_that_isnt_there_is_an_error() -> Result<(), anyhow::Error> {
        let dir = TempDir::new()?;
        let program = dir.path().join("no such tool");
        let (old, new) = diff_files(dir.path(), "a b.txt")?;
        let files = DiffToolFiles { old: &old, old_title: "old", new: &new, new_title: "new" };
        let tool = DiffTool::Custom { exec: format!("\"{}\" \"$OLD\" \"$NEW\"", program.display()) };
        let err = tool.open(&files).unwrap_err();
        assert_eq!(err.to_string(), format!("Couldn't run diff tool {}", program.display()));
        assert_eq!(err.root_cause().downcast_ref::<std::io::Error>().map(std::io::Error::kind), Some(std::io::ErrorKind::NotFound));
        Ok(())
    }
}

/// How the placeholders in a `Custom` command are replaced, from the arguments the fake tool records. The command is
/// split into arguments first, then each placeholder in an argument is replaced by its path, so a path is always part
/// of one argument, quoted or not.
#[cfg(not(windows))]
mod placeholders {
    use super::*;

    fn path(path: &Path) -> &str {
        path.to_str().unwrap()
    }

    async fn merge_arguments(merge: &Merge, args: &str) -> Result<Vec<String>, anyhow::Error> {
        let tool = FakeTool::new().await?;
        tool.merge(&format!("write \"$MERGED\" {args}"), &merge.files()).await?;
        Ok(tool.arguments()?.unwrap()[2..].to_vec())
    }

    async fn diff_arguments(old: &Path, new: &Path, args: &str) -> Result<Vec<String>, anyhow::Error> {
        let tool = FakeTool::new().await?;
        let files = DiffToolFiles { old, old_title: "old", new, new_title: "new" };
        assert!(tool.open(&format!("record {args}"), &files).await?.wait().await?.success());
        Ok(tool.arguments()?.unwrap()[1..].to_vec())
    }

    #[tokio::test]
    async fn merge_paths_replace_their_placeholders() -> Result<(), anyhow::Error> {
        let merge = Merge::new()?;
        let arguments = merge_arguments(&merge, "\"$WORKSPACE\" \"$ANCESTOR\" \"$INCOMING\" \"$MERGED\"").await?;
        assert_eq!(arguments, [path(&merge.workspace), path(&merge.ancestor), path(&merge.incoming), path(&merge.merged)]);
        Ok(())
    }

    #[tokio::test]
    async fn diff_paths_replace_their_placeholders() -> Result<(), anyhow::Error> {
        let dir = TempDir::new()?;
        let (old, new) = diff_files(dir.path(), "a b.txt")?;
        let arguments = diff_arguments(&old, &new, "\"$OLD\" \"$NEW\"").await?;
        assert_eq!(arguments, [path(&old), path(&new)]);
        Ok(())
    }

    #[tokio::test]
    async fn placeholders_are_replaced_inside_quoted_and_partly_quoted_arguments() -> Result<(), anyhow::Error> {
        let merge = Merge::new()?;
        let arguments = merge_arguments(&merge, "--out=\"$MERGED\" \"--base=$ANCESTOR\" -L\"$WORKSPACE\"x '$INCOMING'").await?;
        assert_eq!(arguments, [
            format!("--out={}", path(&merge.merged)),
            format!("--base={}", path(&merge.ancestor)),
            format!("-L{}x", path(&merge.workspace)),
            path(&merge.incoming).to_string(),
        ]);

        let dir = TempDir::new()?;
        let (old, new) = diff_files(dir.path(), "a b.txt")?;
        let arguments = diff_arguments(&old, &new, "--left=\"$OLD\" '--right=$NEW'").await?;
        assert_eq!(arguments, [format!("--left={}", path(&old)), format!("--right={}", path(&new))]);
        Ok(())
    }

    // Unlike in a shell, a path with spaces in it stays one argument when its placeholder isn't quoted
    #[tokio::test]
    async fn an_unquoted_placeholder_is_one_argument() -> Result<(), anyhow::Error> {
        let merge = Merge::new()?;
        let arguments = merge_arguments(&merge, "$WORKSPACE --out=$MERGED").await?;
        assert_eq!(arguments, [path(&merge.workspace).to_string(), format!("--out={}", path(&merge.merged))]);
        Ok(())
    }

    #[tokio::test]
    async fn several_placeholders_in_one_argument_are_all_replaced() -> Result<(), anyhow::Error> {
        let merge = Merge::new()?;
        let arguments = merge_arguments(&merge, "\"$MERGED|$WORKSPACE|$MERGED\"").await?;
        assert_eq!(arguments, [format!("{}|{}|{}", path(&merge.merged), path(&merge.workspace), path(&merge.merged))]);

        let dir = TempDir::new()?;
        let (old, new) = diff_files(dir.path(), "a b.txt")?;
        let arguments = diff_arguments(&old, &new, "$NEW:$OLD").await?;
        assert_eq!(arguments, [format!("{}:{}", path(&new), path(&old))]);
        Ok(())
    }

    // Only the exact upper-case names are placeholders. One followed by more letters is still replaced, as there's no
    // `${...}` form to end it.
    #[tokio::test]
    async fn other_text_with_a_dollar_sign_is_left_as_it_is() -> Result<(), anyhow::Error> {
        let merge = Merge::new()?;
        let arguments = merge_arguments(&merge, "'$merged' '$OLD' '$' '$$' 'a$' '${MERGED}' '$MERGEDX'").await?;
        assert_eq!(arguments, ["$merged", "$OLD", "$", "$$", "a$", "${MERGED}", &format!("{}X", path(&merge.merged))]);

        let dir = TempDir::new()?;
        let (old, new) = diff_files(dir.path(), "a b.txt")?;
        let arguments = diff_arguments(&old, &new, "'$WORKSPACE' '$new'").await?;
        assert_eq!(arguments, ["$WORKSPACE", "$new"]);
        Ok(())
    }

    // A file's own name can have a placeholder's name in it. Each placeholder used to be replaced in turn through the
    // whole argument, so a placeholder named in a path put in before it was replaced too, and the tool got a path that
    // doesn't exist.
    #[tokio::test]
    async fn a_placeholder_in_a_merge_path_is_not_replaced() -> Result<(), anyhow::Error> {
        let merge = Merge::of_file("$MERGED $INCOMING $ANCESTOR $WORKSPACE.txt")?;
        let arguments = merge_arguments(&merge, "\"$WORKSPACE\" \"$ANCESTOR\" \"$INCOMING\" \"$MERGED\"").await?;
        assert_eq!(arguments, [path(&merge.workspace), path(&merge.ancestor), path(&merge.incoming), path(&merge.merged)]);
        assert_eq!(merge.merged()?, "merged by the tool");
        Ok(())
    }

    #[tokio::test]
    async fn a_placeholder_in_a_diff_path_is_not_replaced() -> Result<(), anyhow::Error> {
        let dir = TempDir::new()?;
        let (old, new) = diff_files(dir.path(), "$NEW $OLD.txt")?;
        let arguments = diff_arguments(&old, &new, "\"$OLD\" \"$NEW\"").await?;
        assert_eq!(arguments, [path(&old), path(&new)]);
        Ok(())
    }
}
