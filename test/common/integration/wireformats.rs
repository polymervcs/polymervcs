//! The CBOR the client and server send each other: the frames of a commit upload (`CommitFrame`) and the sync response
//! (`SyncResponse`).
//!
//! The snapshots pin what's sent, in CBOR's diagnostic notation (RFC 8949 section 8: `h'...'` is a byte string), so a
//! change to these types that would change the wire format shows up here.

use common::{
    clientargs::{CommitFrame, CommitMeta, SyncResponse},
    db::{
        blob::{Blob, BlobId},
        blobsize::BlobSize,
        branch::{Branch, BranchId},
        commit::{Commit, CommitId},
        commitchange::{CommitChange, CommitChangeType},
        committedfile::CommittedFile,
        diff::Rename,
        file::{FileEntry, FileId},
        filepath::FilePath,
        lock::{Lock, LockId, LockType},
        lockrule::{LockRule, LockRuleId},
        manytomany::{ancestry::Ancestry, lockruledestinations::LockRuleDestinations},
        onetomany::{
            branchcommits::BranchCommits,
            branchparents::{BranchParents, Parent},
        },
        repository::{Repository, RepositoryId},
        user::UserId,
    },
};
use ciborium::Value;
use dioxus::fullstack::{CborEncoding, Encoding};
use uuid::Uuid;

fn uuid(n: u128) -> Uuid {
    Uuid::from_u128(n)
}

fn time(seconds: i64) -> jiff::Timestamp {
    jiff::Timestamp::from_second(1_767_225_600 + seconds).expect("a valid time")
}

/// A blob of a few bytes
fn blob() -> Blob {
    let bytes = vec![0, 1, 23, 24, 200, 255];
    Blob { blob_id: BlobId::new(&bytes), bytes }
}

fn committed_file(n: u128, entry: FileEntry) -> CommittedFile {
    CommittedFile { file_id: FileId(uuid(n)), creation_time: time(n as i64), revision: 7, entry: toasty::Json(entry) }
}

/// A file of two blobs
fn file_entry() -> FileEntry {
    FileEntry::File(vec![BlobId::new(b"first"), BlobId::new(b"second")])
}

/// Each kind of frame a commit upload has
fn commit_frames() -> Vec<CommitFrame> {
    vec![
        CommitFrame::Meta(CommitMeta {
            message: "A commit".to_owned(),
            workspace_name: "workspace".to_owned(),
            parent: Parent::Branch(BranchId(uuid(1))),
            merge: Some(CommitId(5)),
            root_file_id: FileId(uuid(2)),
            renames: vec![Rename { new_path: "b.txt".to_owned(), old_path: "a.txt".to_owned() }],
        }),
        CommitFrame::Blob(blob()),
        CommitFrame::Ancestry(Ancestry {
            creation_time: time(3),
            revision: 0,
            parent_file_id: FileId(uuid(2)),
            child_file_id: FileId(uuid(3)),
            committed_file: Default::default(),
            file_path: Default::default(),
        }),
        CommitFrame::Path(FilePath { file_id: FileId(uuid(3)), creation_time: time(3), revision: 0, path: "b.txt".to_owned() }),
        CommitFrame::File(committed_file(3, file_entry())),
        CommitFrame::File(committed_file(2, FileEntry::Directory)),
    ]
}

/// A sync response with one of every row it carries
fn sync_response() -> SyncResponse {
    let branch_id = BranchId(uuid(10));
    let user_id = UserId(uuid(11));
    let lock_rule_id = LockRuleId(uuid(12));
    SyncResponse {
        repository: Repository {
            repository_id: RepositoryId(uuid(13)),
            name: "game".to_owned(),
            commit_count: 2,
            blob_size: BlobSize { min: 1, average: 2, max: 3 },
            revision: 9,
            pruned_revision: 4,
        },
        full_resync: true,
        branches: vec![Branch {
            branch_id,
            name: "main".to_owned(),
            creation_time: time(1),
            user_id,
            revision: 1,
            branch_commits: Default::default(),
            branch_parent: Default::default(),
        }],
        commits: vec![Commit {
            commit_id: CommitId(2),
            root_file_id: FileId(uuid(2)),
            message: "A commit".to_owned(),
            creation_time: time(2),
            user_id,
            parent_commit_id: Some(CommitId(1)),
            merge_from_commit_id: None,
            revision: 2,
            branch_commit: Default::default(),
        }],
        branch_commits: vec![BranchCommits {
            branch_id,
            commit_id: CommitId(2),
            creation_time: time(2),
            revision: 2,
            branch: Default::default(),
            commit: Default::default(),
        }],
        branch_parents: vec![BranchParents {
            branch_id,
            creation_time: time(1),
            revision: 1,
            parent: Parent::Commit(CommitId(1)),
            branch: Default::default(),
        }],
        committed_files: vec![committed_file(3, file_entry())],
        file_paths: vec![FilePath { file_id: FileId(uuid(3)), creation_time: time(3), revision: 3, path: "b.txt".to_owned() }],
        ancestries: vec![Ancestry {
            creation_time: time(3),
            revision: 3,
            parent_file_id: FileId(uuid(2)),
            child_file_id: FileId(uuid(3)),
            committed_file: Default::default(),
            file_path: Default::default(),
        }],
        commit_changes: vec![CommitChange {
            commit_id: CommitId(2),
            path: "b.txt".to_owned(),
            change_type: CommitChangeType::Added,
            is_dir: false,
            revision: 2,
        }],
        locks: vec![Lock {
            lock_id: LockId(uuid(14)),
            file_path: "b.txt".to_owned(),
            destination_branch_id: branch_id,
            holder_branch_id: branch_id,
            holder_commit_id: None,
            lock_type: LockType::Locked,
            user_id,
            workspace_name: "workspace".to_owned(),
            creation_time: time(4),
            revision: 5,
        }],
        lock_rules: vec![LockRule {
            lock_rule_id: lock_rule_id.clone(),
            destinations: Default::default(),
            excluded_branches: vec!["main/old".to_owned()],
            pattern: "*.png".to_owned(),
        }],
        lock_rule_destinations: vec![LockRuleDestinations {
            lock_rule_id,
            branch_id,
            lock_rule: Default::default(),
            branch: Default::default(),
        }],
        deleted_branches: vec![BranchId(uuid(15))],
        deleted_commits: vec![CommitId(3)],
        deleted_locks: vec![LockId(uuid(16))],
    }
}

fn encode(value: impl serde::Serialize) -> Vec<u8> {
    CborEncoding::to_bytes(value).expect("it encodes").to_vec()
}

fn decode<T: serde::de::DeserializeOwned>(bytes: &[u8]) -> T {
    CborEncoding::decode(bytes.to_vec().into()).expect("it decodes")
}

fn is_scalar(value: &Value) -> bool {
    !matches!(value, Value::Array(_) | Value::Map(_) | Value::Tag(..))
}

/// `value` in CBOR's diagnostic notation, a map entry or non-scalar array element to a line
fn write_diagnostic(value: &Value, indent: usize, out: &mut String) {
    let pad = "  ".repeat(indent + 1);
    match value {
        Value::Integer(n) => out.push_str(&i128::from(*n).to_string()),
        Value::Bytes(bytes) => {
            out.push_str("h'");
            bytes.iter().for_each(|byte| out.push_str(&format!("{byte:02x}")));
            out.push('\'');
        }
        Value::Float(n) => out.push_str(&format!("{n:?}")),
        Value::Text(text) => out.push_str(&format!("{text:?}")),
        Value::Bool(b) => out.push_str(&b.to_string()),
        Value::Null => out.push_str("null"),
        Value::Tag(tag, value) => {
            out.push_str(&format!("{tag}("));
            write_diagnostic(value, indent, out);
            out.push(')');
        }
        Value::Array(values) if values.iter().all(is_scalar) => {
            out.push('[');
            for (i, value) in values.iter().enumerate() {
                if i > 0 {
                    out.push_str(", ");
                }
                write_diagnostic(value, indent, out);
            }
            out.push(']');
        }
        Value::Array(values) => {
            out.push_str("[\n");
            for value in values {
                out.push_str(&pad);
                write_diagnostic(value, indent + 1, out);
                out.push_str(",\n");
            }
            out.push_str(&"  ".repeat(indent));
            out.push(']');
        }
        Value::Map(entries) if entries.is_empty() => out.push_str("{}"),
        Value::Map(entries) => {
            out.push_str("{\n");
            for (key, value) in entries {
                out.push_str(&pad);
                write_diagnostic(key, indent + 1, out);
                out.push_str(": ");
                write_diagnostic(value, indent + 1, out);
                out.push_str(",\n");
            }
            out.push_str(&"  ".repeat(indent));
            out.push('}');
        }
        _ => unreachable!("ciborium has no other values"),
    }
}

fn diagnostic(bytes: &[u8]) -> String {
    let value: Value = ciborium::from_reader(bytes).expect("valid CBOR");
    let mut out = String::new();
    write_diagnostic(&value, 0, &mut out);
    out
}

#[test]
fn commit_frames_are_sent_as_pinned() {
    let frames: Vec<String> = commit_frames().iter().map(|frame| diagnostic(&encode(frame))).collect();
    insta::assert_snapshot!(frames.join("\n"), @r#"
    {
      "Meta": {
        "message": "A commit",
        "workspace_name": "workspace",
        "parent": {
          "Branch": h'00000000000000000000000000000001',
        },
        "merge": 5,
        "root_file_id": h'00000000000000000000000000000002',
        "renames": [
          {
            "new_path": "b.txt",
            "old_path": "a.txt",
          },
        ],
      },
    }
    {
      "Blob": {
        "blob_id": h'e745757e4e303b0d017b87d51f98010b85636cc287e7aacf612849b3cde2d77d',
        "bytes": h'00011718c8ff',
      },
    }
    {
      "Ancestry": {
        "creation_time": "2026-01-01T00:00:03Z",
        "revision": 0,
        "parent_file_id": h'00000000000000000000000000000002',
        "child_file_id": h'00000000000000000000000000000003',
      },
    }
    {
      "Path": {
        "file_id": h'00000000000000000000000000000003',
        "creation_time": "2026-01-01T00:00:03Z",
        "revision": 0,
        "path": "b.txt",
      },
    }
    {
      "File": {
        "file_id": h'00000000000000000000000000000003',
        "creation_time": "2026-01-01T00:00:03Z",
        "revision": 7,
        "entry": {
          "File": [h'22896bcbc3d1c76a0b90c4c3523dbea532ad63196fafdbd52cced52200d3dae4', h'cd85637651ec7a557bddd61c5ddd1df21ad8bbbaf6c3c098482b3ed1c1014964'],
        },
      },
    }
    {
      "File": {
        "file_id": h'00000000000000000000000000000002',
        "creation_time": "2026-01-01T00:00:02Z",
        "revision": 7,
        "entry": "Directory",
      },
    }
    "#);
}

#[test]
fn the_sync_response_is_sent_as_pinned() {
    insta::assert_snapshot!(diagnostic(&encode(sync_response())), @r#"
    {
      "repository": {
        "repository_id": h'0000000000000000000000000000000d',
        "name": "game",
        "commit_count": 2,
        "blob_size": {
          "min": 1,
          "average": 2,
          "max": 3,
        },
        "revision": 9,
        "pruned_revision": 4,
      },
      "full_resync": true,
      "branches": [
        {
          "branch_id": h'0000000000000000000000000000000a',
          "name": "main",
          "creation_time": "2026-01-01T00:00:01Z",
          "user_id": h'0000000000000000000000000000000b',
          "revision": 1,
        },
      ],
      "commits": [
        {
          "commit_id": 2,
          "root_file_id": h'00000000000000000000000000000002',
          "message": "A commit",
          "creation_time": "2026-01-01T00:00:02Z",
          "user_id": h'0000000000000000000000000000000b',
          "parent_commit_id": 1,
          "merge_from_commit_id": null,
          "revision": 2,
        },
      ],
      "branch_commits": [
        {
          "branch_id": h'0000000000000000000000000000000a',
          "commit_id": 2,
          "creation_time": "2026-01-01T00:00:02Z",
          "revision": 2,
        },
      ],
      "branch_parents": [
        {
          "branch_id": h'0000000000000000000000000000000a',
          "creation_time": "2026-01-01T00:00:01Z",
          "revision": 1,
          "parent": {
            "Commit": 1,
          },
        },
      ],
      "committed_files": [
        {
          "file_id": h'00000000000000000000000000000003',
          "creation_time": "2026-01-01T00:00:03Z",
          "revision": 7,
          "entry": {
            "File": [h'22896bcbc3d1c76a0b90c4c3523dbea532ad63196fafdbd52cced52200d3dae4', h'cd85637651ec7a557bddd61c5ddd1df21ad8bbbaf6c3c098482b3ed1c1014964'],
          },
        },
      ],
      "file_paths": [
        {
          "file_id": h'00000000000000000000000000000003',
          "creation_time": "2026-01-01T00:00:03Z",
          "revision": 3,
          "path": "b.txt",
        },
      ],
      "ancestries": [
        {
          "creation_time": "2026-01-01T00:00:03Z",
          "revision": 3,
          "parent_file_id": h'00000000000000000000000000000002',
          "child_file_id": h'00000000000000000000000000000003',
        },
      ],
      "commit_changes": [
        {
          "commit_id": 2,
          "path": "b.txt",
          "change_type": "Added",
          "is_dir": false,
          "revision": 2,
        },
      ],
      "locks": [
        {
          "lock_id": h'0000000000000000000000000000000e',
          "file_path": "b.txt",
          "destination_branch_id": h'0000000000000000000000000000000a',
          "holder_branch_id": h'0000000000000000000000000000000a',
          "holder_commit_id": null,
          "lock_type": "Locked",
          "user_id": h'0000000000000000000000000000000b',
          "workspace_name": "workspace",
          "creation_time": "2026-01-01T00:00:04Z",
          "revision": 5,
        },
      ],
      "lock_rules": [
        {
          "lock_rule_id": h'0000000000000000000000000000000c',
          "excluded_branches": ["main/old"],
          "pattern": "*.png",
        },
      ],
      "lock_rule_destinations": [
        {
          "lock_rule_id": h'0000000000000000000000000000000c',
          "branch_id": h'0000000000000000000000000000000a',
        },
      ],
      "deleted_branches": [h'0000000000000000000000000000000f'],
      "deleted_commits": [3],
      "deleted_locks": [h'00000000000000000000000000000010'],
    }
    "#);
}

/// Each frame and the sync response decode to what was sent, so they send the same again. (They have no `PartialEq`.)
#[test]
fn what_is_sent_decodes_to_the_same() {
    for frame in commit_frames() {
        assert_eq!(encode(decode::<CommitFrame>(&encode(&frame))), encode(&frame), "{frame:?}");
    }
    assert_eq!(encode(decode::<SyncResponse>(&encode(sync_response()))), encode(sync_response()));
}

/// A blob is sent at about its own size, whatever its bytes.
#[test]
fn a_blob_is_sent_at_its_size() {
    let bytes = vec![0xff; 1024 * 1024];
    let frame = encode(CommitFrame::Blob(Blob { blob_id: BlobId::new(&bytes), bytes }));
    assert_eq!(frame.len(), 1024 * 1024 + 60);
    assert_eq!(encode(BlobId::new(b"")).len(), 34);
}

/// A blob ID of any other length is refused.
#[test]
fn a_blob_id_of_the_wrong_length_is_refused() {
    for len in [0, 31, 33] {
        let decoded: Option<BlobId> = CborEncoding::decode(encode(Value::Bytes(vec![7; len])).into());
        assert_eq!(decoded, None, "{len} bytes");
    }
}

/// JSON has no byte strings, so blob IDs are saved as 32 integers (a file's in `CommittedFile.entry`, in the client's
/// and server's databases, and a merge's in `workspace.db`, which the saved JSON tests pin).
#[test]
fn blob_ids_are_saved_in_json_as_integers() -> Result<(), anyhow::Error> {
    let json = serde_json::to_string(&file_entry())?;
    insta::assert_snapshot!(json, @r#"{"File":[[34,137,107,203,195,209,199,106,11,144,196,195,82,61,190,165,50,173,99,25,111,175,219,213,44,206,213,34,0,211,218,228],[205,133,99,118,81,236,122,85,123,221,214,28,93,221,29,242,26,216,187,186,246,195,192,152,72,43,62,209,193,1,73,100]]}"#);
    assert_eq!(serde_json::from_str::<FileEntry>(&json)?, file_entry());
    Ok(())
}
