use std::{ffi::OsString, io::ErrorKind, path::Path, process::ExitStatus};

use anyhow::Context;
use serde::{Deserialize, Serialize};
use tokio::process::Command;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Hash)]
pub enum MergeTool {
    BeyondCompare,
    Meld,
    Custom {
        exec: String,
    },
}

pub struct MergeToolFiles<'a> {
    pub workspace: &'a Path,
    pub workspace_title: &'a str,
    pub ancestor: &'a Path,
    pub ancestor_title: &'a str,
    pub incoming: &'a Path,
    pub incoming_title: &'a str,
    pub merged: &'a Path,
}

impl MergeTool {
    pub async fn merge(&self, files: &MergeToolFiles<'_>) -> Result<(), anyhow::Error> {
        tokio::fs::copy(files.workspace, files.merged).await?;
        let unsaved_modified = tokio::fs::metadata(files.merged).await?.modified()?;
        let unsaved_bytes = tokio::fs::read(files.merged).await?;

        let status = self.run(files).await?;

        // Some merge tools' exit codes describe the files rather than whether the merge worked (Beyond Compare's do), so only a saved result counts
        let saved = match tokio::fs::metadata(files.merged).await {
            Ok(metadata) => metadata.modified()? != unsaved_modified || tokio::fs::read(files.merged).await? != unsaved_bytes,
            Err(err) if err.kind() == ErrorKind::NotFound => false,
            Err(err) => return Err(err.into()),
        };
        if !saved {
            return Err(anyhow::anyhow!("The merge tool closed without saving ({})", status));
        }
        Ok(())
    }

    // Waits for the merge tool to be closed
    async fn run(&self, files: &MergeToolFiles<'_>) -> Result<ExitStatus, anyhow::Error> {
        match self {
            MergeTool::BeyondCompare => {
                let args = beyond_compare_args(files);
                // Like git's bc mergetool, bcomp is preferred since it waits for the merge where bcompare doesn't, but Linux only has bcompare
                match Command::new("bcomp").args(&args).status().await {
                    Err(err) if err.kind() == ErrorKind::NotFound => {
                        Command::new("bcompare").args(args).status().await.context("Couldn't run Beyond Compare (bcomp or bcompare)")
                    },
                    status => status.context("Couldn't run Beyond Compare (bcomp)"),
                }
            },
            // Meld waits for the merge's tab to be closed, even when it hands the merge to an already open window
            MergeTool::Meld => Command::new("meld").args(meld_args(files)).status().await.context("Couldn't run Meld (meld)"),
            MergeTool::Custom { exec } => {
                let Some(args) = shlex::split(exec) else {
                    return Err(anyhow::anyhow!("Couldn't parse the merge tool command {}", exec));
                };
                let mut args = args.into_iter().map(|arg| arg
                    .replace("$WORKSPACE", &files.workspace.to_string_lossy())
                    .replace("$ANCESTOR", &files.ancestor.to_string_lossy())
                    .replace("$INCOMING", &files.incoming.to_string_lossy())
                    .replace("$MERGED", &files.merged.to_string_lossy()));
                let Some(program) = args.next() else {
                    return Err(anyhow::anyhow!("The merge tool command is empty"));
                };
                Command::new(&program).args(args).status().await.with_context(|| format!("Couldn't run merge tool {}", program))
            },
        }
    }
}

fn beyond_compare_args(files: &MergeToolFiles) -> [OsString; 7] {
    let switch = if cfg!(windows) { "/" } else { "-" };
    [
        OsString::from(format!("{switch}title1={}", files.incoming_title)),
        OsString::from(format!("{switch}title2={}", files.workspace_title)),
        OsString::from(format!("{switch}title3={}", files.ancestor_title)),
        OsString::from(files.incoming),
        OsString::from(files.workspace),
        OsString::from(files.ancestor),
        OsString::from(files.merged),
    ]
}

fn meld_args(files: &MergeToolFiles) -> [OsString; 12] {
    [
        OsString::from("--auto-merge"),
        OsString::from("--label"),
        OsString::from(files.workspace_title),
        OsString::from("--label"),
        OsString::from(files.ancestor_title),
        OsString::from("--label"),
        OsString::from(files.incoming_title),
        OsString::from("--output"),
        OsString::from(files.merged),
        OsString::from(files.workspace),
        OsString::from(files.ancestor),
        OsString::from(files.incoming),
    ]
}

#[cfg(all(test, unix))]
mod tests {
    use std::path::PathBuf;

    use super::*;

    struct Sides {
        workspace: PathBuf,
        ancestor: PathBuf,
        incoming: PathBuf,
        merged: PathBuf,
    }

    impl Sides {
        fn write(dir: &Path, file_name: &str, workspace: &str, ancestor: &str, incoming: &str) -> Self {
            let [workspace_file, ancestor_file, incoming_file, merged_file] = ["workspace", "ancestor", "incoming", "merged"].map(|side| dir.join(side).join(file_name));
            for (file, contents) in [(&workspace_file, workspace), (&ancestor_file, ancestor), (&incoming_file, incoming), (&merged_file, "")] {
                std::fs::create_dir_all(file.parent().unwrap()).unwrap();
                std::fs::write(file, contents).unwrap();
            }
            Sides { workspace: workspace_file, ancestor: ancestor_file, incoming: incoming_file, merged: merged_file }
        }

        fn files(&self) -> MergeToolFiles<'_> {
            MergeToolFiles {
                workspace: &self.workspace,
                workspace_title: "workspace",
                ancestor: &self.ancestor,
                ancestor_title: "ancestor",
                incoming: &self.incoming,
                incoming_title: "incoming",
                merged: &self.merged,
            }
        }
    }

    fn custom(exec: &str) -> MergeTool {
        MergeTool::Custom { exec: exec.to_string() }
    }

    #[tokio::test]
    async fn custom_gets_each_file_as_one_arg() {
        let dir = tempfile::tempdir().unwrap();
        let sides = Sides::write(dir.path(), "with spaces.txt", "workspace\n", "ancestor\n", "incoming\n");

        let merge_tool = custom(r#"sh -c 'cat "$1" "$2" "$3" > "$4"' sh $WORKSPACE $ANCESTOR "$INCOMING" '$MERGED'"#);
        let status = merge_tool.run(&sides.files()).await.unwrap();

        assert!(status.success());
        assert_eq!(std::fs::read_to_string(&sides.merged).unwrap(), "workspace\nancestor\nincoming\n");
    }

    #[tokio::test]
    async fn custom_rejects_unparseable_and_empty_commands() {
        let path = Path::new("unused");
        let files = MergeToolFiles { workspace: path, workspace_title: "", ancestor: path, ancestor_title: "", incoming: path, incoming_title: "", merged: path };

        assert!(custom(r#"meld "$MERGED"#).run(&files).await.is_err());
        assert!(custom("  ").run(&files).await.is_err());
        assert!(custom("pvcs-no-such-merge-tool").run(&files).await.is_err());
    }

    #[tokio::test]
    async fn merge_closed_without_saving_fails() {
        let dir = tempfile::tempdir().unwrap();
        let sides = Sides::write(dir.path(), "a.txt", "workspace\n", "ancestor\n", "incoming\n");

        // Whatever the exit code says
        for exec in ["true", "false"] {
            let err = custom(exec).merge(&sides.files()).await.unwrap_err();
            assert!(err.to_string().contains("closed without saving"), "{err:#}");
        }
        // Left as the workspace's version, which merge starts it from
        assert_eq!(std::fs::read_to_string(&sides.merged).unwrap(), "workspace\n");
    }

    #[tokio::test]
    async fn merge_saved_succeeds() {
        let dir = tempfile::tempdir().unwrap();
        let sides = Sides::write(dir.path(), "a.txt", "workspace\n", "ancestor\n", "incoming\n");

        custom(r#"sh -c 'printf "merged\n" > "$1"' sh $MERGED"#).merge(&sides.files()).await.unwrap();

        assert_eq!(std::fs::read_to_string(&sides.merged).unwrap(), "merged\n");
    }

    #[tokio::test]
    async fn merge_saved_unchanged_succeeds() {
        let dir = tempfile::tempdir().unwrap();
        let sides = Sides::write(dir.path(), "a.txt", "workspace\n", "ancestor\n", "incoming\n");

        // Saving the workspace's version as the result is still a merge. The sleep gets past the file system's timestamp granularity.
        custom(r#"sh -c 'sleep 0.1; cp "$1" "$2"' sh $WORKSPACE $MERGED"#).merge(&sides.files()).await.unwrap();

        assert_eq!(std::fs::read_to_string(&sides.merged).unwrap(), "workspace\n");
    }

    #[test]
    fn beyond_compare_args_follow_plastic_scm() {
        let args = beyond_compare_args(&MergeToolFiles {
            workspace: Path::new("/tmp/workspace/a.txt"),
            workspace_title: "a.txt (workspace, main)",
            ancestor: Path::new("/tmp/ancestor/a.txt"),
            ancestor_title: "a.txt (ancestor)",
            incoming: Path::new("/tmp/incoming/a.txt"),
            incoming_title: "a.txt (incoming, main/testing)",
            merged: Path::new("/tmp/merged/a.txt"),
        });

        assert_eq!(args, [
            "-title1=a.txt (incoming, main/testing)",
            "-title2=a.txt (workspace, main)",
            "-title3=a.txt (ancestor)",
            "/tmp/incoming/a.txt",
            "/tmp/workspace/a.txt",
            "/tmp/ancestor/a.txt",
            "/tmp/merged/a.txt",
        ]);
    }

    #[test]
    fn meld_args_follow_git() {
        let args = meld_args(&MergeToolFiles {
            workspace: Path::new("/tmp/workspace/a.txt"),
            workspace_title: "a.txt (workspace, main)",
            ancestor: Path::new("/tmp/ancestor/a.txt"),
            ancestor_title: "a.txt (ancestor)",
            incoming: Path::new("/tmp/incoming/a.txt"),
            incoming_title: "a.txt (incoming, main/testing)",
            merged: Path::new("/tmp/merged/a.txt"),
        });

        assert_eq!(args, [
            "--auto-merge",
            "--label",
            "a.txt (workspace, main)",
            "--label",
            "a.txt (ancestor)",
            "--label",
            "a.txt (incoming, main/testing)",
            "--output",
            "/tmp/merged/a.txt",
            "/tmp/workspace/a.txt",
            "/tmp/ancestor/a.txt",
            "/tmp/incoming/a.txt",
        ]);
    }

    // Opens Beyond Compare on a conflict in PVCS_BC_TEST_DIR and prints whether the merge counted once it's closed
    #[tokio::test]
    #[ignore = "opens Beyond Compare, which has to be closed by hand"]
    async fn beyond_compare_by_hand() {
        merge_by_hand(MergeTool::BeyondCompare, "PVCS_BC_TEST_DIR").await;
    }

    // Opens Meld on a conflict in PVCS_MELD_TEST_DIR and prints whether the merge counted once it's closed
    #[tokio::test]
    #[ignore = "opens Meld, which has to be closed by hand"]
    async fn meld_by_hand() {
        merge_by_hand(MergeTool::Meld, "PVCS_MELD_TEST_DIR").await;
    }

    async fn merge_by_hand(merge_tool: MergeTool, dir_var: &str) {
        let dir = PathBuf::from(std::env::var(dir_var).unwrap_or_else(|_| panic!("{dir_var} not set")));
        let sides = Sides::write(
            &dir,
            "greet.rs",
            "fn greet() {\n    println!(\"Hello from the workspace\");\n}\n\nfn main() {\n    greet();\n}\n\n// Workspace only\n",
            "fn greet() {\n    println!(\"Hello\");\n}\n\nfn main() {\n    greet();\n}\n",
            "// Incoming only\n\nfn greet() {\n    println!(\"Hello from incoming\");\n}\n\nfn main() {\n    greet();\n}\n",
        );

        let result = merge_tool.merge(&sides.files()).await;

        println!("RESULT: {:?}", result.map_err(|err| format!("{err:#}")));
        println!("MERGED:\n{}", std::fs::read_to_string(&sides.merged).unwrap());
    }
}
