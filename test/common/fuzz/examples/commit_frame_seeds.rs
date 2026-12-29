//! Writes one file for each kind of commit frame a client sends into the folder it's given, to start the
//! `commit_frame` target's corpus from frames that decode, rather than from bytes that seldom do.
//!
//! `cargo run --example commit_frame_seeds -- corpus/commit_frame` (from this folder, with the stable toolchain).

use std::path::PathBuf;

use common::{
    clientargs::{CommitFrame, CommitMeta},
    db::{
        blob::{Blob, BlobId},
        branch::BranchId,
        commit::CommitId,
        committedfile::CommittedFile,
        diff::Rename,
        file::{FileEntry, FileId},
        manytomany::ancestry::Ancestry,
        onetomany::branchparents::Parent,
        workspaceid::WorkspaceId,
    },
    paths::RepoPath,
};
use dioxus_fullstack::{CborEncoding, Encoding};
use uuid::Uuid;

fn time(seconds: i64) -> jiff::Timestamp {
    jiff::Timestamp::from_second(1_767_225_600 + seconds).expect("a valid time")
}

fn committed_file(n: u128, path: &str, entry: FileEntry) -> CommittedFile {
    CommittedFile {
        file_id: FileId(Uuid::from_u128(n)),
        creation_time: time(n as i64),
        revision: 7,
        path: RepoPath::from_slash(path),
        entry: toasty::Json(entry),
    }
}

fn frames() -> Vec<(&'static str, CommitFrame)> {
    let meta = |parent, merge, renames| CommitFrame::Meta(CommitMeta {
        message: "A commit".to_owned(),
        workspace_id: WorkspaceId(Uuid::from_u128(15)),
        parent,
        merge,
        root_file_id: FileId(Uuid::from_u128(2)),
        renames,
    });
    let rename = Rename { new_path: RepoPath::from_slash("b/c.txt"), old_path: RepoPath::from_slash("a.txt") };
    let bytes = vec![0, 1, 23, 24, 200, 255];
    vec![
        ("meta_branch", meta(Parent::Branch(BranchId(Uuid::from_u128(1))), Some(CommitId(5)), vec![rename])),
        ("meta_commit", meta(Parent::Commit(CommitId(4)), None, Vec::new())),
        ("blob", CommitFrame::Blob(Blob { blob_id: BlobId::new(&bytes), bytes })),
        ("ancestry", CommitFrame::Ancestry(Ancestry {
            creation_time: time(3),
            revision: 0,
            parent_file_id: FileId(Uuid::from_u128(2)),
            child_file_id: FileId(Uuid::from_u128(3)),
            committed_file: Default::default(),
        })),
        ("file", CommitFrame::File(committed_file(3, "b/c.txt", FileEntry::File(vec![BlobId::new(b"first"), BlobId::new(b"second")])))),
        ("folder", CommitFrame::File(committed_file(2, "", FileEntry::Directory))),
    ]
}

fn main() -> Result<(), anyhow::Error> {
    let folder = PathBuf::from(std::env::args().nth(1).ok_or_else(|| anyhow::anyhow!("Give the folder to write to"))?);
    std::fs::create_dir_all(&folder)?;
    for (name, frame) in frames() {
        let bytes = CborEncoding::to_bytes(&frame).ok_or_else(|| anyhow::anyhow!("{name} doesn't encode"))?;
        std::fs::write(folder.join(name), &bytes)?;
    }
    Ok(())
}
