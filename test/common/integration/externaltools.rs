//! `MergeTool::merge` and `DiffTool::open` running a `Custom` tool: `FakeTool`, whose first argument picks what it
//! does. Outside Windows it also records the arguments it got, to check how `$OLD`, `$NEW`, `$WORKSPACE`, `$ANCESTOR`,
//! `$INCOMING` and `$MERGED` are replaced. Commands that are refused before anything runs are in `toolcommands.rs`.
//! Beyond Compare and Meld, which are run by name, run fake programs put on `PATH` (`FakePrograms`).

use std::{
    fs,
    path::{Path, PathBuf},
};

use common::{
    localconfig::{
        difftool::{DiffTool, DiffToolFiles},
        mergetool::{MergeTool, MergeToolFiles},
    },
    testing::FakeTool,
};
use tempfile::TempDir;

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

    // The fake tool's `join`, which other tests use to see what a merge tool was given
    #[tokio::test]
    async fn a_result_joining_the_three_sides() -> Result<(), anyhow::Error> {
        let tool = FakeTool::new().await?;
        let merge = Merge::new()?;
        tool.merge("join \"$WORKSPACE\" \"$ANCESTOR\" \"$INCOMING\" \"$MERGED\"", &merge.files()).await?;
        assert_eq!(merge.merged()?, "workspaceancestorincoming");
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

    // Only a merged file that isn't there is not saving: one that can't be looked at isn't known to be unsaved. Here
    // its folder is replaced by a file.
    #[cfg(not(windows))]
    #[tokio::test]
    async fn a_merged_file_that_cant_be_looked_at_is_an_error() -> Result<(), anyhow::Error> {
        let merge = Merge::new()?;
        let tool = MergeTool::Custom { exec: r#"sh -c 'folder=${1%/*}; rm -r "$folder" && printf x > "$folder"' sh "$MERGED""#.to_string() };
        let err = tool.merge(&merge.files()).await.unwrap_err();
        assert_eq!(err.root_cause().downcast_ref::<std::io::Error>().map(std::io::Error::kind), Some(std::io::ErrorKind::NotADirectory));
        assert!(merge.merged.parent().unwrap().is_file());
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

/// Beyond Compare and Meld, run by name with fake programs on `PATH` (see `FakePrograms`), so whatever is installed
/// isn't run. Beyond Compare is `bcomp`, which waits for the merge, or `bcompare` where there's no `bcomp`, as on
/// Linux. Each test merges and opens a diff.
#[cfg(not(windows))]
mod by_name {
    use common::testing::faketool::{FakeProgram::*, FakePrograms};

    use super::*;

    fn path(path: &Path) -> String {
        path.to_str().unwrap().to_string()
    }

    fn diff_files(dir: &Path) -> Result<(PathBuf, PathBuf), anyhow::Error> {
        super::diff_files(dir, "a b.txt")
    }

    fn files<'a>(old: &'a Path, new: &'a Path) -> DiffToolFiles<'a> {
        DiffToolFiles { old, old_title: "a b.txt (committed)", new, new_title: "a b.txt (workspace)" }
    }

    /// The arguments Beyond Compare gets for `merge`, from its unit tests
    fn beyond_compare_merge_arguments(merge: &Merge) -> Vec<String> {
        vec![
            "-title1=a b.txt (incoming, main/feature)".to_string(),
            "-title2=a b.txt (workspace, main)".to_string(),
            "-title3=a b.txt (ancestor)".to_string(),
            path(&merge.incoming),
            path(&merge.workspace),
            path(&merge.ancestor),
            path(&merge.merged),
        ]
    }

    fn beyond_compare_diff_arguments(old: &Path, new: &Path) -> Vec<String> {
        vec!["-title1=a b.txt (committed)".to_string(), "-title2=a b.txt (workspace)".to_string(), path(old), path(new)]
    }

    /// Runs Beyond Compare as a merge tool and as a diff tool, checking that `program` ran each time with the right
    /// arguments
    async fn run_beyond_compare(programs: &FakePrograms, program: &str) -> Result<(), anyhow::Error> {
        let merge = Merge::new()?;
        MergeTool::BeyondCompare.merge(&merge.files()).await?;
        assert_eq!(merge.merged()?, format!("saved by {program}"));
        assert_eq!(programs.arguments(program)?, Some(beyond_compare_merge_arguments(&merge)));
        programs.clear()?;

        let dir = TempDir::new()?;
        let (old, new) = diff_files(dir.path())?;
        assert!(DiffTool::BeyondCompare.open(&files(&old, &new))?.wait().await?.success());
        assert_eq!(programs.arguments(program)?, Some(beyond_compare_diff_arguments(&old, &new)));
        Ok(())
    }

    #[tokio::test]
    async fn beyond_compare_is_bcomp_where_there_is_one() -> Result<(), anyhow::Error> {
        let test = concat!(module_path!(), "::beyond_compare_is_bcomp_where_there_is_one");
        let Some(programs) = FakePrograms::on_path(&[Saves("bcomp"), Saves("bcompare")], test).await? else { return Ok(()) };
        run_beyond_compare(&programs, "bcomp").await?;
        assert_eq!(programs.arguments("bcompare")?, None);
        Ok(())
    }

    #[tokio::test]
    async fn beyond_compare_is_bcompare_where_there_is_no_bcomp() -> Result<(), anyhow::Error> {
        let test = concat!(module_path!(), "::beyond_compare_is_bcompare_where_there_is_no_bcomp");
        let Some(programs) = FakePrograms::on_path(&[Saves("bcompare")], test).await? else { return Ok(()) };
        run_beyond_compare(&programs, "bcompare").await
    }

    // Only a `bcomp` that isn't there sends it to `bcompare`
    #[tokio::test]
    async fn a_bcomp_that_cant_be_run_is_an_error() -> Result<(), anyhow::Error> {
        let test = concat!(module_path!(), "::a_bcomp_that_cant_be_run_is_an_error");
        let Some(programs) = FakePrograms::on_path(&[CantRun("bcomp"), Saves("bcompare")], test).await? else { return Ok(()) };
        let merge = Merge::new()?;
        let err = MergeTool::BeyondCompare.merge(&merge.files()).await.unwrap_err();
        assert_eq!(err.to_string(), "Couldn't run Beyond Compare (bcomp)");
        assert_eq!(err.root_cause().downcast_ref::<std::io::Error>().map(std::io::Error::kind), Some(std::io::ErrorKind::PermissionDenied));

        let dir = TempDir::new()?;
        let (old, new) = diff_files(dir.path())?;
        let err = DiffTool::BeyondCompare.open(&files(&old, &new)).unwrap_err();
        assert_eq!(err.to_string(), "Couldn't run Beyond Compare (bcomp)");
        assert_eq!(err.root_cause().downcast_ref::<std::io::Error>().map(std::io::Error::kind), Some(std::io::ErrorKind::PermissionDenied));
        assert_eq!(programs.arguments("bcompare")?, None);
        Ok(())
    }

    #[tokio::test]
    async fn beyond_compare_not_there_is_an_error() -> Result<(), anyhow::Error> {
        let test = concat!(module_path!(), "::beyond_compare_not_there_is_an_error");
        let Some(_programs) = FakePrograms::on_path(&[Saves("meld")], test).await? else { return Ok(()) };
        let merge = Merge::new()?;
        let err = MergeTool::BeyondCompare.merge(&merge.files()).await.unwrap_err();
        assert_eq!(err.to_string(), "Couldn't run Beyond Compare (bcomp or bcompare)");
        assert_eq!(err.root_cause().downcast_ref::<std::io::Error>().map(std::io::Error::kind), Some(std::io::ErrorKind::NotFound));

        let dir = TempDir::new()?;
        let (old, new) = diff_files(dir.path())?;
        let err = DiffTool::BeyondCompare.open(&files(&old, &new)).unwrap_err();
        assert_eq!(err.to_string(), "Couldn't run Beyond Compare (bcomp or bcompare)");
        assert_eq!(err.root_cause().downcast_ref::<std::io::Error>().map(std::io::Error::kind), Some(std::io::ErrorKind::NotFound));
        Ok(())
    }

    #[tokio::test]
    async fn meld_is_meld() -> Result<(), anyhow::Error> {
        let test = concat!(module_path!(), "::meld_is_meld");
        let Some(programs) = FakePrograms::on_path(&[Saves("meld")], test).await? else { return Ok(()) };
        let merge = Merge::new()?;
        MergeTool::Meld.merge(&merge.files()).await?;
        assert_eq!(merge.merged()?, "saved by meld");
        assert_eq!(programs.arguments("meld")?, Some(vec![
            "--auto-merge".to_string(),
            "--label".to_string(),
            "a b.txt (workspace, main)".to_string(),
            "--label".to_string(),
            "a b.txt (ancestor)".to_string(),
            "--label".to_string(),
            "a b.txt (incoming, main/feature)".to_string(),
            "--output".to_string(),
            path(&merge.merged),
            path(&merge.workspace),
            path(&merge.ancestor),
            path(&merge.incoming),
        ]));
        programs.clear()?;

        let dir = TempDir::new()?;
        let (old, new) = diff_files(dir.path())?;
        assert!(DiffTool::Meld.open(&files(&old, &new))?.wait().await?.success());
        assert_eq!(programs.arguments("meld")?, Some(vec![
            "--label".to_string(),
            "a b.txt (committed)".to_string(),
            "--label".to_string(),
            "a b.txt (workspace)".to_string(),
            path(&old),
            path(&new),
        ]));
        Ok(())
    }

    #[tokio::test]
    async fn meld_not_there_is_an_error() -> Result<(), anyhow::Error> {
        let test = concat!(module_path!(), "::meld_not_there_is_an_error");
        let Some(_programs) = FakePrograms::on_path(&[Saves("bcomp")], test).await? else { return Ok(()) };
        let merge = Merge::new()?;
        let err = MergeTool::Meld.merge(&merge.files()).await.unwrap_err();
        assert_eq!(err.to_string(), "Couldn't run Meld (meld)");
        let dir = TempDir::new()?;
        let (old, new) = diff_files(dir.path())?;
        let err = DiffTool::Meld.open(&files(&old, &new)).unwrap_err();
        assert_eq!(err.to_string(), "Couldn't run Meld (meld)");
        Ok(())
    }

    // The fake programs' own checks, as the tests above pass wherever they don't run

    #[tokio::test]
    async fn a_test_failing_with_the_fake_programs_fails() -> Result<(), anyhow::Error> {
        let test = concat!(module_path!(), "::a_test_failing_with_the_fake_programs_fails");
        match FakePrograms::on_path(&[], test).await {
            Ok(Some(_)) => Err(anyhow::anyhow!("failing where the fake programs are on PATH")),
            Ok(None) => panic!("{test} passed with the fake programs on PATH"),
            Err(err) => {
                assert!(err.to_string().contains("failing where the fake programs are on PATH"), "{err}");
                Ok(())
            },
        }
    }

    #[tokio::test]
    async fn a_test_that_isnt_there_fails() {
        let test = concat!(module_path!(), "::no_such_test");
        let err = FakePrograms::on_path(&[], test).await.err().unwrap();
        assert!(err.to_string().contains("didn't pass"), "{err}");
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
