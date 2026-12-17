//! The JSON the client saves on the user's machine: the local config (`~/.pvcs/config.json`), and the merge in
//! progress that `workspace.db` keeps as JSON text in the `Workspace` row's `active_merge` column.
//!
//! The snapshots pin what's written, so a change to these types that would change the saved JSON shows up here.

use std::{collections::HashMap, path::PathBuf};

use common::{
    auth::validation::serverurl::ServerUrl,
    db::{
        blob::BlobId,
        commit::CommitId,
        file::{FileEntry, FileId},
        op::merge::{ConflictKind, ConflictResolution, MergeConflict, MergeFile, MergeFileType},
    },
    localconfig::{
        difftool::DiffTool,
        localconfig::{GuiState, GuiViewState, LocalConfig, SignedInState, WorkspaceViewState},
        mergetool::MergeTool,
    },
    open_workspace_db,
    testing::{TestWorkspace, rp},
    workspace::{
        activemerge::ActiveMerge,
        manytomany::pendingfile::PendingFileType,
        mergedfile::{MergedFile, MergedFileType, PreMergeFile},
        workspace::Workspace,
    },
};
use rstest::rstest;
use uuid::Uuid;

fn file_id(n: u128) -> FileId {
    FileId(Uuid::from_u128(n))
}

/// A config with every field set to something other than its default
fn full_config() -> Result<LocalConfig, anyhow::Error> {
    Ok(LocalConfig {
        workspaces: vec![PathBuf::from("/home/user/game"), PathBuf::from("/home/user/old game")],
        gui_state: GuiState::SignedIn(SignedInState {
            server_url: ServerUrl::try_new("pvcs.example.com")?,
            gui_view: GuiViewState::Workspace(WorkspaceViewState {
                workspace_dir: PathBuf::from("/home/user/game"),
                changed_items_expanded: true,
                added_items_expanded: false,
                deleted_items_expanded: true,
                renamed_items_expanded: false,
            }),
        }),
        merge_tool: Some(MergeTool::Custom { exec: r#"tool "$WORKSPACE" "$MERGED""#.to_owned() }),
        diff_tool: Some(DiffTool::BeyondCompare),
        // One entry, since a `HashMap` is written in no particular order
        column_widths: HashMap::from([("branches".to_owned(), vec![120.0, 80.5])]),
    })
}

/// A merge with conflicts left to resolve, with one of everything it can hold
fn resolving_merge() -> ActiveMerge {
    ActiveMerge::ResolvingMerge {
        from_commit_id: CommitId(7),
        conflicts: toasty::Json(vec![MergeConflict {
            path: rp("art/hero.png"),
            from: file_id(1),
            ancestor: file_id(2),
            to: file_id(3),
            resolution: Some(ConflictResolution::KeepIncoming),
            kind: ConflictKind::Contents,
        }, MergeConflict {
            path: rp("art/Hero.png"),
            from: file_id(6),
            ancestor: file_id(7),
            to: file_id(7),
            resolution: None,
            kind: ConflictKind::SameName { workspace_path: rp("art/hero.png") },
        }]),
        clean_files: toasty::Json(vec![MergeFile {
            path: rp("levels"),
            merge_file_type: MergeFileType::Add { added_file_id: file_id(4) },
            is_dir: true,
        }]),
        merged_files: toasty::Json(vec![MergedFile {
            path: rp("readme.txt"),
            merged_file_type: MergedFileType::Changed { changed_file_id: file_id(5) },
            is_dir: false,
            resolution: Some(ConflictResolution::Merged),
            entry: Some(FileEntry::File(vec![BlobId::new(b"readme")])),
            pre_merge: Some(PreMergeFile {
                pending_file_type: PendingFileType::RenamedAndChanged { renamed_and_changed_file_id: file_id(5) },
                is_dir: false,
                to_be_committed: true,
                entry: Some(FileEntry::File(vec![])),
            }),
        }]),
    }
}

/// A merge whose conflicts are all resolved, waiting to be committed
fn merge_ready() -> ActiveMerge {
    ActiveMerge::MergeReady {
        from_commit_id: CommitId(8),
        merged_files: toasty::Json(vec![
            MergedFile {
                path: rp("new"),
                merged_file_type: MergedFileType::Add { added_file_id: file_id(6) },
                is_dir: true,
                resolution: None,
                entry: Some(FileEntry::Directory),
                pre_merge: None,
            },
            MergedFile {
                path: rp("old"),
                merged_file_type: MergedFileType::Delete { delete_file_id: file_id(7) },
                is_dir: true,
                resolution: None,
                entry: None,
                pre_merge: None,
            },
        ]),
    }
}

// Local config

#[test]
fn the_default_config_is_written_like_this() -> Result<(), anyhow::Error> {
    insta::assert_snapshot!(serde_json::to_string_pretty(&LocalConfig::default())?, @r#"
    {
      "workspaces": [],
      "gui_state": "SignedOut",
      "merge_tool": null,
      "diff_tool": null,
      "column_widths": {}
    }
    "#);
    Ok(())
}

/// `LocalConfig::write` writes `to_string_pretty`
#[test]
fn a_full_config_is_written_like_this() -> Result<(), anyhow::Error> {
    insta::assert_snapshot!(serde_json::to_string_pretty(&full_config()?)?, @r#"
    {
      "workspaces": [
        "/home/user/game",
        "/home/user/old game"
      ],
      "gui_state": {
        "SignedIn": {
          "server_url": "pvcs.example.com",
          "gui_view": {
            "Workspace": {
              "workspace_dir": "/home/user/game",
              "changed_items_expanded": true,
              "added_items_expanded": false,
              "deleted_items_expanded": true,
              "renamed_items_expanded": false
            }
          }
        }
      },
      "merge_tool": {
        "Custom": {
          "exec": "tool \"$WORKSPACE\" \"$MERGED\""
        }
      },
      "diff_tool": "BeyondCompare",
      "column_widths": {
        "branches": [
          120.0,
          80.5
        ]
      }
    }
    "#);
    Ok(())
}

#[test]
fn a_full_config_loads_back_unchanged() -> Result<(), anyhow::Error> {
    let config = full_config()?;
    assert_eq!(serde_json::from_str::<LocalConfig>(&serde_json::to_string_pretty(&config)?)?, config);
    Ok(())
}

#[rstest]
#[case::beyond_compare(MergeTool::BeyondCompare, r#""BeyondCompare""#)]
#[case::meld(MergeTool::Meld, r#""Meld""#)]
#[case::custom(MergeTool::Custom { exec: "tool $MERGED".to_owned() }, r#"{"Custom":{"exec":"tool $MERGED"}}"#)]
fn each_merge_tool_is_written_like_this(#[case] tool: MergeTool, #[case] json: &str) -> Result<(), anyhow::Error> {
    assert_eq!(serde_json::to_string(&tool)?, json);
    assert_eq!(serde_json::from_str::<MergeTool>(json)?, tool);
    Ok(())
}

#[rstest]
#[case::beyond_compare(DiffTool::BeyondCompare, r#""BeyondCompare""#)]
#[case::meld(DiffTool::Meld, r#""Meld""#)]
#[case::custom(DiffTool::Custom { exec: "tool $OLD $NEW".to_owned() }, r#"{"Custom":{"exec":"tool $OLD $NEW"}}"#)]
fn each_diff_tool_is_written_like_this(#[case] tool: DiffTool, #[case] json: &str) -> Result<(), anyhow::Error> {
    assert_eq!(serde_json::to_string(&tool)?, json);
    assert_eq!(serde_json::from_str::<DiffTool>(json)?, tool);
    Ok(())
}

#[test]
fn the_signed_out_and_home_states_are_written_as_strings() -> Result<(), anyhow::Error> {
    assert_eq!(serde_json::to_string(&GuiState::SignedOut)?, r#""SignedOut""#);
    assert_eq!(serde_json::to_string(&GuiViewState::Home)?, r#""Home""#);
    Ok(())
}

#[rstest]
#[case::an_empty_object("{}")]
#[case::every_field_null_or_empty(
    r#"{"workspaces": [], "gui_state": "SignedOut", "merge_tool": null, "diff_tool": null, "column_widths": {}}"#
)]
#[case::only_unknown_fields(r#"{"added_by_a_newer_version": [1, 2, 3]}"#)]
fn a_config_without_settings_loads_as_the_default(#[case] json: &str) -> Result<(), anyhow::Error> {
    assert_eq!(serde_json::from_str::<LocalConfig>(json)?, LocalConfig::default());
    Ok(())
}

/// A tool this version doesn't know (say one a newer version added) fails the whole config, so `read_or_recover`
/// moves it aside and starts from the default.
#[test]
fn a_config_with_an_unknown_merge_tool_does_not_load() {
    assert!(serde_json::from_str::<LocalConfig>(r#"{"merge_tool": "NewTool"}"#).is_err());
}

/// A server address edited by hand is read as the sign-in form reads one typed.
#[test]
fn a_server_address_saved_with_a_scheme_loads_as_it_would_be_typed() -> Result<(), anyhow::Error> {
    let json = r#"{"gui_state": {"SignedIn": {"server_url": "HTTPS://PVCS.example.com/", "gui_view": "Home"}}}"#;
    let GuiState::SignedIn(signed_in) = serde_json::from_str::<LocalConfig>(json)?.gui_state else { panic!("signed out") };
    assert_eq!(signed_in.server_url, ServerUrl::try_new("pvcs.example.com")?);
    Ok(())
}

/// A server address the sign-in form would refuse fails the whole config, so `read_or_recover` moves it aside and
/// starts from the default.
#[rstest]
#[case::empty("")]
#[case::another_scheme("ftp://pvcs.example.com")]
#[case::a_username("user@pvcs.example.com")]
fn a_config_with_a_server_address_that_is_refused_does_not_load(#[case] server_url: &str) {
    let json = format!(r#"{{"gui_state": {{"SignedIn": {{"server_url": "{server_url}", "gui_view": "Home"}}}}}}"#);
    assert!(serde_json::from_str::<LocalConfig>(&json).is_err(), "{json}");
}

// The merge in progress, in `workspace.db`

#[test]
fn no_merge_is_saved_as_null() -> Result<(), anyhow::Error> {
    assert_eq!(serde_json::to_string(&None::<ActiveMerge>)?, "null");
    assert_eq!(serde_json::from_str::<Option<ActiveMerge>>("null")?, None);
    Ok(())
}

#[test]
fn a_merge_with_conflicts_is_saved_like_this() -> Result<(), anyhow::Error> {
    insta::assert_snapshot!(serde_json::to_string_pretty(&Some(resolving_merge()))?, @r#"
    {
      "ResolvingMerge": {
        "from_commit_id": 7,
        "conflicts": [
          {
            "path": [
              "art",
              "hero.png"
            ],
            "from": "00000000-0000-0000-0000-000000000001",
            "ancestor": "00000000-0000-0000-0000-000000000002",
            "to": "00000000-0000-0000-0000-000000000003",
            "resolution": "KeepIncoming",
            "kind": "Contents"
          },
          {
            "path": [
              "art",
              "Hero.png"
            ],
            "from": "00000000-0000-0000-0000-000000000006",
            "ancestor": "00000000-0000-0000-0000-000000000007",
            "to": "00000000-0000-0000-0000-000000000007",
            "resolution": null,
            "kind": {
              "SameName": {
                "workspace_path": [
                  "art",
                  "hero.png"
                ]
              }
            }
          }
        ],
        "clean_files": [
          {
            "path": [
              "levels"
            ],
            "merge_file_type": {
              "Add": {
                "added_file_id": "00000000-0000-0000-0000-000000000004"
              }
            },
            "is_dir": true
          }
        ],
        "merged_files": [
          {
            "path": [
              "readme.txt"
            ],
            "merged_file_type": {
              "Changed": {
                "changed_file_id": "00000000-0000-0000-0000-000000000005"
              }
            },
            "is_dir": false,
            "resolution": "Merged",
            "entry": {
              "File": [
                [
                  74,
                  79,
                  2,
                  121,
                  60,
                  217,
                  240,
                  9,
                  204,
                  163,
                  124,
                  22,
                  132,
                  58,
                  60,
                  150,
                  52,
                  22,
                  205,
                  232,
                  73,
                  191,
                  218,
                  8,
                  194,
                  198,
                  2,
                  118,
                  122,
                  218,
                  130,
                  253
                ]
              ]
            },
            "pre_merge": {
              "pending_file_type": {
                "RenamedAndChanged": {
                  "renamed_and_changed_file_id": "00000000-0000-0000-0000-000000000005"
                }
              },
              "is_dir": false,
              "to_be_committed": true,
              "entry": {
                "File": []
              }
            }
          }
        ]
      }
    }
    "#);
    Ok(())
}

#[test]
fn a_merge_ready_to_commit_is_saved_like_this() -> Result<(), anyhow::Error> {
    insta::assert_snapshot!(serde_json::to_string_pretty(&Some(merge_ready()))?, @r#"
    {
      "MergeReady": {
        "from_commit_id": 8,
        "merged_files": [
          {
            "path": [
              "new"
            ],
            "merged_file_type": {
              "Add": {
                "added_file_id": "00000000-0000-0000-0000-000000000006"
              }
            },
            "is_dir": true,
            "resolution": null,
            "entry": "Directory",
            "pre_merge": null
          },
          {
            "path": [
              "old"
            ],
            "merged_file_type": {
              "Delete": {
                "delete_file_id": "00000000-0000-0000-0000-000000000007"
              }
            },
            "is_dir": true,
            "resolution": null,
            "entry": null,
            "pre_merge": null
          }
        ]
      }
    }
    "#);
    Ok(())
}

#[rstest]
#[case::resolving(resolving_merge())]
#[case::ready(merge_ready())]
fn a_saved_merge_loads_back_unchanged(#[case] merge: ActiveMerge) -> Result<(), anyhow::Error> {
    let json = serde_json::to_string(&Some(merge.clone()))?;
    assert_eq!(serde_json::from_str::<Option<ActiveMerge>>(&json)?, Some(merge));
    Ok(())
}

/// What the column holds, read with SQL rather than through the model
async fn saved_active_merge(ws: &TestWorkspace) -> Result<toasty::stmt::Value, anyhow::Error> {
    let mut workspace_db = open_workspace_db(&ws.dir).await?;
    let mut rows = toasty::sql::query("SELECT active_merge FROM workspaces").exec(&mut workspace_db).await?;
    assert_eq!(rows.len(), 1);
    let toasty::stmt::Value::Record(mut row) = rows.remove(0) else { anyhow::bail!("expected a record") };
    Ok(row.fields.remove(0))
}

/// The column holds `serde_json::to_string` of the `Option<ActiveMerge>`, which the tests above check
#[rstest]
#[case::none(None)]
#[case::resolving(Some(resolving_merge()))]
#[case::ready(Some(merge_ready()))]
#[tokio::test]
async fn the_workspace_database_saves_the_merge_as_its_json(#[case] merge: Option<ActiveMerge>) -> Result<(), anyhow::Error> {
    let ws = TestWorkspace::new().await?;
    let mut workspace_db = open_workspace_db(&ws.dir).await?;
    Workspace::update_by_workspace_id(ws.workspace().await?.workspace_id).active_merge(merge.clone()).exec(&mut workspace_db).await?;

    assert_eq!(saved_active_merge(&ws).await?, toasty::stmt::Value::String(serde_json::to_string(&merge)?));
    assert_eq!(*ws.workspace().await?.active_merge, merge);
    Ok(())
}
