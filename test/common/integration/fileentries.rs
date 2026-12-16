//! A workspace's blob store (`Blob::{read, write, write_if_new}`, `BlobId::delete`), and writing and deleting the
//! files and folders of commits from it (`write_file_entry`, `delete_file_entry`, `delete_file_entry_except_ignored`).
//! Each test works in its own temporary folder.

use std::{collections::HashSet, path::PathBuf};

use common::{
    db::{
        blob::{Blob, BlobId},
        file::FileEntry,
    },
    paths::{delete_file_entry, delete_file_entry_except_ignored, write_file_entry},
    workspace::ignore::{Case, Ignore, PVCS_IGNORE_FILE},
};
use rstest::rstest;
use tempfile::TempDir;
use common::testing::rp;

fn blob(bytes: &[u8]) -> Blob {
    Blob { blob_id: BlobId::new(bytes), bytes: bytes.to_vec() }
}

/// A temporary folder with a blob store at `blobs`, holding a blob for each of `contents`. Returns the folder, the
/// store, and the blobs' IDs in order.
fn store(contents: &[&[u8]]) -> Result<(TempDir, PathBuf, Vec<BlobId>), anyhow::Error> {
    let dir = TempDir::new()?;
    let blobs_dir = dir.path().join("blobs");
    let mut blob_ids = vec![];
    for bytes in contents {
        let blob = blob(bytes);
        blob.write(&blobs_dir)?;
        blob_ids.push(blob.blob_id);
    }
    Ok((dir, blobs_dir, blob_ids))
}

mod blob_store {
    use super::*;

    #[rstest]
    #[case::some_bytes(b"some bytes")]
    #[case::empty(b"")]
    #[case::not_utf8(&[0, 0xff, 0xfe, b'\n', 0])]
    fn a_written_blob_reads_back(#[case] bytes: &[u8]) -> Result<(), anyhow::Error> {
        let (_dir, blobs_dir, _) = store(&[])?;
        let blob = blob(bytes);
        blob.write(&blobs_dir)?;
        assert_eq!(Blob::read(&blob.blob_id, &blobs_dir), Some(blob));
        Ok(())
    }

    #[test]
    fn a_blob_is_a_file_at_its_ids_path_in_the_store() -> Result<(), anyhow::Error> {
        // The store's folder needn't exist yet: it and the four folders of the ID's path are created.
        let (_dir, blobs_dir, _) = store(&[])?;
        let blob = blob(b"abc");
        blob.write(&blobs_dir)?;
        assert_eq!(std::fs::read(blobs_dir.join(blob.blob_id.path()))?, b"abc");
        Ok(())
    }

    #[test]
    fn a_missing_blob_reads_as_none() -> Result<(), anyhow::Error> {
        let (_dir, blobs_dir, _) = store(&[b"there"])?;
        assert_eq!(Blob::read(&BlobId::new(b"not there"), &blobs_dir), None);
        // Nor does a store that doesn't exist make an error.
        assert_eq!(Blob::read(&BlobId::new(b"there"), &blobs_dir.join("nothing")), None);
        Ok(())
    }

    #[test]
    fn writing_a_blob_replaces_what_was_at_its_path() -> Result<(), anyhow::Error> {
        let (_dir, blobs_dir, _) = store(&[])?;
        let blob = blob(b"right");
        Blob { blob_id: blob.blob_id, bytes: b"something longer and wrong".to_vec() }.write(&blobs_dir)?;
        blob.write(&blobs_dir)?;
        assert_eq!(Blob::read(&blob.blob_id, &blobs_dir), Some(blob));
        Ok(())
    }

    #[test]
    fn write_if_new_writes_a_missing_blob() -> Result<(), anyhow::Error> {
        let (_dir, blobs_dir, _) = store(&[b"another"])?;
        let blob = blob(b"new");
        assert!(blob.write_if_new(&blobs_dir)?);
        assert_eq!(Blob::read(&blob.blob_id, &blobs_dir), Some(blob));
        Ok(())
    }

    #[test]
    fn write_if_new_creates_the_store() -> Result<(), anyhow::Error> {
        let (_dir, blobs_dir, _) = store(&[])?;
        let blob = blob(b"new");
        assert!(blob.write_if_new(&blobs_dir)?);
        assert_eq!(Blob::read(&blob.blob_id, &blobs_dir), Some(blob));
        Ok(())
    }

    /// Blobs are named by their content, so one already there isn't read or written again: whatever is at its path
    /// stays.
    #[test]
    fn write_if_new_leaves_a_blob_thats_there() -> Result<(), anyhow::Error> {
        let (_dir, blobs_dir, _) = store(&[])?;
        let blob = blob(b"new");
        let already_there = Blob { blob_id: blob.blob_id, bytes: b"already there".to_vec() };
        already_there.write(&blobs_dir)?;
        assert!(!blob.write_if_new(&blobs_dir)?);
        assert_eq!(Blob::read(&blob.blob_id, &blobs_dir), Some(already_there));
        Ok(())
    }

    #[test]
    fn writing_into_a_store_that_is_a_file_is_an_error() -> Result<(), anyhow::Error> {
        let (_dir, blobs_dir, _) = store(&[])?;
        std::fs::write(&blobs_dir, "a file")?;
        assert!(blob(b"abc").write(&blobs_dir).is_err());
        assert!(blob(b"abc").write_if_new(&blobs_dir).is_err());
        Ok(())
    }

    #[test]
    fn delete_removes_only_that_blob() -> Result<(), anyhow::Error> {
        let (_dir, blobs_dir, blob_ids) = store(&[b"one", b"two"])?;
        blob_ids[0].delete(&blobs_dir)?;
        assert_eq!(Blob::read(&blob_ids[0], &blobs_dir), None);
        assert_eq!(Blob::read(&blob_ids[1], &blobs_dir), Some(blob(b"two")));
        Ok(())
    }

    /// A failed commit deletes the blobs it wrote, and one may already be gone.
    #[test]
    fn deleting_a_missing_blob_is_fine() -> Result<(), anyhow::Error> {
        let (_dir, blobs_dir, blob_ids) = store(&[b"one"])?;
        blob_ids[0].delete(&blobs_dir)?;
        blob_ids[0].delete(&blobs_dir)?;
        BlobId::new(b"never written").delete(&blobs_dir)?;
        BlobId::new(b"never written").delete(&blobs_dir.join("no store"))?;
        Ok(())
    }

    #[test]
    fn deleting_a_folder_at_a_blobs_path_is_an_error() -> Result<(), anyhow::Error> {
        let (_dir, blobs_dir, _) = store(&[])?;
        let blob_id = BlobId::new(b"abc");
        std::fs::create_dir_all(blobs_dir.join(blob_id.path()).join("inside"))?;
        assert!(blob_id.delete(&blobs_dir).is_err());
        assert!(blobs_dir.join(blob_id.path()).join("inside").is_dir());
        Ok(())
    }
}

mod write_file_entry {
    use super::*;

    fn file(blob_ids: &[BlobId]) -> FileEntry {
        FileEntry::File(blob_ids.to_vec())
    }

    #[rstest]
    #[case::one_blob(&[0], b"first,")]
    #[case::several_in_order(&[0, 1, 2], b"first,second,third")]
    #[case::out_of_order(&[2, 0, 1], b"thirdfirst,second,")]
    #[case::repeated(&[1, 1, 0, 1], b"second,second,first,second,")]
    #[case::with_an_empty_blob(&[0, 3, 1], b"first,second,")]
    #[case::only_an_empty_blob(&[3], b"")]
    #[case::no_blobs(&[], b"")]
    #[tokio::test]
    async fn a_file_is_its_blobs_one_after_another(#[case] blobs: &[usize], #[case] expected: &[u8]) -> Result<(), anyhow::Error> {
        let (dir, blobs_dir, blob_ids) = store(&[b"first,", b"second,", b"third", b""])?;
        let blob_ids: Vec<_> = blobs.iter().map(|&i| blob_ids[i]).collect();
        let path = dir.path().join("f.bin");
        write_file_entry(path.clone(), blobs_dir, file(&blob_ids)).await?;
        assert_eq!(std::fs::read(path)?, expected);
        Ok(())
    }

    #[tokio::test]
    async fn the_folders_a_file_is_in_are_created() -> Result<(), anyhow::Error> {
        let (dir, blobs_dir, blob_ids) = store(&[b"content"])?;
        let path = dir.path().join("a/b/c/f.txt");
        write_file_entry(path.clone(), blobs_dir, file(&blob_ids)).await?;
        assert_eq!(std::fs::read(path)?, b"content");
        Ok(())
    }

    #[tokio::test]
    async fn a_file_replaces_the_file_that_was_there() -> Result<(), anyhow::Error> {
        let (dir, blobs_dir, blob_ids) = store(&[b"short"])?;
        let path = dir.path().join("f.txt");
        std::fs::write(&path, "a longer file that was there before")?;
        write_file_entry(path.clone(), blobs_dir, file(&blob_ids)).await?;
        assert_eq!(std::fs::read(path)?, b"short");
        Ok(())
    }

    /// The blobs are all checked before the file is opened, as opening it empties it: a failed write leaves what was
    /// there.
    #[rstest]
    #[case::the_only_blob(&[None])]
    #[case::the_first_blob(&[None, Some(0)])]
    #[case::a_later_blob(&[Some(0), Some(1), None])]
    #[tokio::test]
    async fn a_missing_blob_is_an_error_and_leaves_the_file_as_it_was(#[case] blobs: &[Option<usize>]) -> Result<(), anyhow::Error> {
        let (dir, blobs_dir, blob_ids) = store(&[b"first,", b"second,"])?;
        let missing = BlobId::new(b"missing");
        let blob_ids: Vec<_> = blobs.iter().map(|i| i.map_or(missing, |i| blob_ids[i])).collect();

        let existing = dir.path().join("existing.txt");
        std::fs::write(&existing, "what was there")?;
        let err = write_file_entry(existing.clone(), blobs_dir.clone(), file(&blob_ids)).await.expect_err("missing blob");
        assert!(err.to_string().contains("not found"), "{err}");
        assert_eq!(std::fs::read_to_string(&existing)?, "what was there");

        let new = dir.path().join("new/new.txt");
        write_file_entry(new.clone(), blobs_dir, file(&blob_ids)).await.expect_err("missing blob");
        assert!(!new.try_exists()?);
        Ok(())
    }

    #[tokio::test]
    async fn a_folder_is_created_with_the_folders_its_in() -> Result<(), anyhow::Error> {
        let (dir, blobs_dir, _) = store(&[])?;
        let path = dir.path().join("a/b/c");
        write_file_entry(path.clone(), blobs_dir, FileEntry::Directory).await?;
        assert!(path.is_dir());
        assert_eq!(std::fs::read_dir(path)?.count(), 0);
        Ok(())
    }

    #[tokio::test]
    async fn a_folder_thats_there_keeps_what_it_holds() -> Result<(), anyhow::Error> {
        let (dir, blobs_dir, _) = store(&[])?;
        let path = dir.path().join("a");
        std::fs::create_dir(&path)?;
        std::fs::write(path.join("f.txt"), "kept")?;
        write_file_entry(path.clone(), blobs_dir, FileEntry::Directory).await?;
        assert_eq!(std::fs::read_to_string(path.join("f.txt"))?, "kept");
        Ok(())
    }

    /// Callers delete what's there first when a file becomes a folder or a folder a file, so a mismatch is an error,
    /// not something deleted here.
    #[tokio::test]
    async fn a_folder_where_a_file_is_is_an_error() -> Result<(), anyhow::Error> {
        let (dir, blobs_dir, _) = store(&[])?;
        let path = dir.path().join("a");
        std::fs::write(&path, "a file")?;
        assert!(write_file_entry(path.clone(), blobs_dir, FileEntry::Directory).await.is_err());
        assert_eq!(std::fs::read_to_string(path)?, "a file");
        Ok(())
    }

    #[tokio::test]
    async fn a_file_where_a_folder_is_is_an_error() -> Result<(), anyhow::Error> {
        let (dir, blobs_dir, blob_ids) = store(&[b"content"])?;
        let path = dir.path().join("a");
        std::fs::create_dir(&path)?;
        std::fs::write(path.join("f.txt"), "kept")?;
        assert!(write_file_entry(path.clone(), blobs_dir, file(&blob_ids)).await.is_err());
        assert_eq!(std::fs::read_to_string(path.join("f.txt"))?, "kept");
        Ok(())
    }

    #[tokio::test]
    async fn a_file_under_a_file_is_an_error() -> Result<(), anyhow::Error> {
        let (dir, blobs_dir, blob_ids) = store(&[b"content"])?;
        std::fs::write(dir.path().join("a"), "a file")?;
        assert!(write_file_entry(dir.path().join("a/f.txt"), blobs_dir, file(&blob_ids)).await.is_err());
        assert_eq!(std::fs::read_to_string(dir.path().join("a"))?, "a file");
        Ok(())
    }
}

mod delete_file_entry {
    use super::*;

    #[tokio::test]
    async fn a_file_is_removed() -> Result<(), anyhow::Error> {
        let dir = TempDir::new()?;
        std::fs::write(dir.path().join("f.txt"), "f")?;
        std::fs::write(dir.path().join("g.txt"), "g")?;
        delete_file_entry(dir.path().join("f.txt")).await?;
        assert!(!dir.path().join("f.txt").try_exists()?);
        assert!(dir.path().join("g.txt").is_file());
        Ok(())
    }

    #[rstest]
    #[case::empty(&[])]
    #[case::with_files_and_folders(&["f.txt", "sub/g.txt", "sub/deeper/h.txt", "sub/empty/"])]
    #[tokio::test]
    async fn a_folder_is_removed_with_everything_in_it(#[case] contents: &[&str]) -> Result<(), anyhow::Error> {
        let dir = TempDir::new()?;
        let folder = dir.path().join("a");
        std::fs::create_dir(&folder)?;
        for path in contents {
            let path = folder.join(path);
            match path.to_str().is_some_and(|path| path.ends_with('/')) {
                true => std::fs::create_dir_all(path)?,
                false => {
                    std::fs::create_dir_all(path.parent().unwrap())?;
                    std::fs::write(path, "x")?;
                },
            }
        }
        std::fs::write(dir.path().join("a.txt"), "next to it")?;
        delete_file_entry(folder.clone()).await?;
        assert!(!folder.try_exists()?);
        assert!(dir.path().join("a.txt").is_file());
        Ok(())
    }

    /// Callers check that something is there first.
    #[tokio::test]
    async fn nothing_there_is_an_error() -> Result<(), anyhow::Error> {
        let dir = TempDir::new()?;
        assert!(delete_file_entry(dir.path().join("missing")).await.is_err());
        assert!(delete_file_entry(dir.path().join("missing/f.txt")).await.is_err());
        Ok(())
    }

    /// Deleting a link removes the link, never what it points to, even when that's a folder (outside the workspace,
    /// say).
    #[cfg(unix)]
    mod links {
        use std::os::unix::fs::symlink;

        use super::*;

        fn outside() -> Result<TempDir, anyhow::Error> {
            let outside = TempDir::new()?;
            std::fs::create_dir(outside.path().join("folder"))?;
            std::fs::write(outside.path().join("folder/kept.txt"), "kept")?;
            std::fs::write(outside.path().join("kept.txt"), "kept")?;
            Ok(outside)
        }

        fn assert_outside_kept(outside: &TempDir) -> Result<(), anyhow::Error> {
            assert_eq!(std::fs::read_to_string(outside.path().join("folder/kept.txt"))?, "kept");
            assert_eq!(std::fs::read_to_string(outside.path().join("kept.txt"))?, "kept");
            Ok(())
        }

        #[rstest]
        #[case::to_a_folder("folder")]
        #[case::to_a_file("kept.txt")]
        #[case::to_nothing("missing")]
        #[tokio::test]
        async fn a_link_is_removed_and_not_followed(#[case] target: &str) -> Result<(), anyhow::Error> {
            let outside = outside()?;
            let dir = TempDir::new()?;
            let link = dir.path().join("link");
            symlink(outside.path().join(target), &link)?;
            delete_file_entry(link.clone()).await?;
            assert!(std::fs::symlink_metadata(&link).is_err(), "the link is gone");
            assert_outside_kept(&outside)
        }

        #[tokio::test]
        async fn a_link_in_a_folder_is_removed_and_not_followed() -> Result<(), anyhow::Error> {
            let outside = outside()?;
            let dir = TempDir::new()?;
            std::fs::create_dir(dir.path().join("a"))?;
            symlink(outside.path().join("folder"), dir.path().join("a/link"))?;
            symlink(outside.path().join("kept.txt"), dir.path().join("a/file_link"))?;
            delete_file_entry(dir.path().join("a")).await?;
            assert!(!dir.path().join("a").try_exists()?);
            assert_outside_kept(&outside)
        }
    }
}

mod delete_file_entry_except_ignored {
    use super::*;

    /// A temporary workspace folder holding `entries`: a path ending in `/` is a folder, and any other a file whose
    /// contents follow a `=`, if any (`".pvcsignore=*.tmp"`). Parent folders are implied.
    fn workspace(entries: &[&str]) -> Result<TempDir, anyhow::Error> {
        let dir = TempDir::new()?;
        for entry in entries {
            let (path, contents) = entry.split_once('=').unwrap_or((entry, "x"));
            match path.strip_suffix('/') {
                Some(folder) => std::fs::create_dir_all(dir.path().join(folder))?,
                None => {
                    let path = dir.path().join(path);
                    std::fs::create_dir_all(path.parent().unwrap())?;
                    std::fs::write(path, contents.replace("\\n", "\n"))?;
                },
            }
        }
        Ok(dir)
    }

    /// Everything in `dir`, sorted, with folders ending in `/`. Links aren't followed, and are listed like files.
    fn on_disk(dir: &TempDir) -> Result<Vec<String>, anyhow::Error> {
        fn walk(folder: &std::path::Path, prefix: &str, entries: &mut Vec<String>) -> Result<(), anyhow::Error> {
            for entry in std::fs::read_dir(folder)? {
                let entry = entry?;
                let path = format!("{prefix}{}", entry.file_name().to_string_lossy());
                match entry.file_type()?.is_dir() {
                    true => {
                        entries.push(format!("{path}/"));
                        walk(&entry.path(), &format!("{path}/"), entries)?;
                    },
                    false => entries.push(path),
                }
            }
            Ok(())
        }
        let mut entries = vec![];
        walk(dir.path(), "", &mut entries)?;
        entries.sort();
        Ok(entries)
    }

    /// Deletes `path` in a workspace holding `entries`, none of them tracked but `path`, matching case as on Linux, and
    /// gives back what's left.
    fn delete(entries: &[&str], path: &str) -> Result<Vec<String>, anyhow::Error> {
        delete_tracked(entries, path, &[])
    }

    /// [`delete`] with `tracked` the paths that are tracked.
    fn delete_tracked(entries: &[&str], path: &str, tracked: &[&str]) -> Result<Vec<String>, anyhow::Error> {
        let dir = workspace(entries)?;
        let tracked = tracked.iter().map(|path| rp(path)).collect::<HashSet<_>>();
        delete_file_entry_except_ignored(dir.path(), &mut Ignore::with_case(dir.path(), Case::Sensitive), &rp(path), &tracked)?;
        on_disk(&dir)
    }

    #[test]
    fn a_file_is_removed() -> Result<(), anyhow::Error> {
        assert_eq!(delete(&["f.txt", "g.txt", "a/f.txt"], "a/f.txt")?, ["a/", "f.txt", "g.txt"]);
        Ok(())
    }

    /// Ignoring never applies to tracked files, and the path given is one, so a file is removed even when its name
    /// matches a pattern.
    #[test]
    fn a_file_is_removed_even_when_it_matches_a_pattern() -> Result<(), anyhow::Error> {
        let left = delete(&[".pvcsignore=*.log", "a/debug.log", "a/other.log"], "a/debug.log")?;
        assert_eq!(left, [".pvcsignore", "a/", "a/other.log"]);
        Ok(())
    }

    #[test]
    fn a_folder_with_nothing_ignored_is_removed_with_everything_in_it() -> Result<(), anyhow::Error> {
        let left = delete(&["a/f.txt", "a/sub/g.txt", "a/sub/deeper/h.txt", "a/empty/", "a.txt", "b/"], "a")?;
        assert_eq!(left, ["a.txt", "b/"]);
        Ok(())
    }

    #[test]
    fn ignored_files_stay_with_the_folders_they_are_in() -> Result<(), anyhow::Error> {
        let left = delete(
            &[".pvcsignore=*.tmp", "a/f.txt", "a/f.tmp", "a/sub/g.txt", "a/sub/g.tmp", "a/gone/h.txt", "a/empty/"],
            "a",
        )?;
        assert_eq!(left, [".pvcsignore", "a/", "a/f.tmp", "a/sub/", "a/sub/g.tmp"]);
        Ok(())
    }

    /// An ignored folder is left whole: nothing under it can be re-included, so nothing in it is checked.
    #[test]
    fn an_ignored_folder_in_it_is_left_alone() -> Result<(), anyhow::Error> {
        let left = delete(
            &[".pvcsignore=build/\\n!keep.txt", "a/f.txt", "a/build/out.o", "a/build/keep.txt", "a/build/sub/x.txt"],
            "a",
        )?;
        assert_eq!(left, [".pvcsignore", "a/", "a/build/", "a/build/keep.txt", "a/build/out.o", "a/build/sub/", "a/build/sub/x.txt"]);
        Ok(())
    }

    #[rstest]
    #[case::ignored_itself("build")]
    #[case::in_an_ignored_folder("build/sub")]
    fn a_folder_that_is_ignored_is_left_alone(#[case] path: &str) -> Result<(), anyhow::Error> {
        let entries = [".pvcsignore=build/", "build/out.o", "build/sub/x.txt"];
        assert_eq!(delete(&entries, path)?, [".pvcsignore", "build/", "build/out.o", "build/sub/", "build/sub/x.txt"]);
        Ok(())
    }

    /// Even when there's nothing in it: an ignored folder that isn't tracked isn't touched, whatever it holds.
    #[rstest]
    #[case::ignored_itself(&["build/"], "build", &[".pvcsignore", "build/"])]
    #[case::in_an_ignored_folder(&["build/sub/"], "build/sub", &[".pvcsignore", "build/", "build/sub/"])]
    fn an_empty_folder_that_is_ignored_is_left_alone(#[case] entries: &[&str], #[case] path: &str, #[case] expected: &[&str]) -> Result<(), anyhow::Error> {
        let entries = [&[".pvcsignore=build/"][..], entries].concat();
        assert_eq!(delete(&entries, path)?, expected);
        Ok(())
    }

    /// `build/` only matches folders.
    #[test]
    fn a_folder_pattern_does_not_keep_a_file() -> Result<(), anyhow::Error> {
        assert_eq!(delete(&[".pvcsignore=build/", "a/build", "a/f.txt"], "a")?, [".pvcsignore"]);
        Ok(())
    }

    #[test]
    fn a_negated_file_is_removed() -> Result<(), anyhow::Error> {
        let left = delete(&[".pvcsignore=*.log\\n!keep.log", "a/keep.log", "a/other.log"], "a")?;
        assert_eq!(left, [".pvcsignore", "a/", "a/other.log"]);
        Ok(())
    }

    /// The patterns of a `.pvcsignore` in the folder count, and override shallower ones. It's removed itself unless
    /// a pattern matches it.
    #[rstest]
    #[case::own_patterns(&["a/.pvcsignore=*.tmp", "a/f.tmp", "a/sub/g.tmp", "a/f.txt"], &["a/", "a/f.tmp", "a/sub/", "a/sub/g.tmp"])]
    #[case::overriding_the_roots(&[".pvcsignore=*.tmp", "a/.pvcsignore=!keep.tmp", "a/keep.tmp", "a/f.tmp"], &[".pvcsignore", "a/", "a/f.tmp"])]
    #[case::ignoring_itself(&["a/.pvcsignore=.pvcsignore\\n*.tmp", "a/f.tmp", "a/f.txt"], &["a/", "a/.pvcsignore", "a/f.tmp"])]
    fn a_pvcsignore_in_the_folder_counts(#[case] entries: &[&str], #[case] expected: &[&str]) -> Result<(), anyhow::Error> {
        assert_eq!(delete(entries, "a")?, expected);
        Ok(())
    }

    /// Like git's own folder, a `.pvcs` folder is always ignored, as is a file of that name, or a name some system
    /// reads as it, since no commit can have one.
    #[test]
    fn a_pvcs_folder_or_file_in_it_is_left_alone() -> Result<(), anyhow::Error> {
        let left = delete(&["a/.pvcs/pvcs.db", "a/sub/.PVCS", "a/f.txt", "a/.pvcs2"], "a")?;
        assert_eq!(left, ["a/", "a/.pvcs/", "a/.pvcs/pvcs.db", "a/sub/", "a/sub/.PVCS"]);
        Ok(())
    }

    #[rstest]
    #[case::sensitive(Case::Sensitive, &[])]
    #[case::fold(Case::Fold, &["a/", "a/f.tmp"])]
    fn patterns_match_by_the_case_mode_given(#[case] case: Case, #[case] expected: &[&str]) -> Result<(), anyhow::Error> {
        let dir = workspace(&[".pvcsignore=*.TMP", "a/f.tmp", "a/f.txt"])?;
        delete_file_entry_except_ignored(dir.path(), &mut Ignore::with_case(dir.path(), case), &rp("a"), &HashSet::new())?;
        let left = on_disk(&dir)?;
        assert_eq!(left.iter().filter(|path| *path != PVCS_IGNORE_FILE).collect::<Vec<_>>(), expected.iter().collect::<Vec<_>>());
        Ok(())
    }

    /// Callers share one `Ignore` across every path they delete, in no particular order (`find_diffs`' deletes come
    /// out of a `HashMap`), so the rules that decide what's kept must be the ones there were before any of them. A
    /// `.pvcsignore` deleted first used to take its patterns with it, removing the files it ignored in a folder deleted
    /// after it.
    #[rstest]
    #[case::rules_first(&["a/.pvcsignore", "a/sub"])]
    #[case::folder_first(&["a/sub", "a/.pvcsignore"])]
    fn a_deleted_pvcsignore_still_counts_for_later_paths(#[case] paths: &[&str]) -> Result<(), anyhow::Error> {
        let dir = workspace(&["a/.pvcsignore=*.tmp", "a/sub/f.txt", "a/sub/cache.tmp", "a/kept.txt"])?;
        let mut ignore = Ignore::with_case(dir.path(), Case::Sensitive);
        for path in paths {
            delete_file_entry_except_ignored(dir.path(), &mut ignore, &rp(path), &HashSet::new())?;
        }
        assert_eq!(on_disk(&dir)?, ["a/", "a/kept.txt", "a/sub/", "a/sub/cache.tmp"]);
        Ok(())
    }

    /// Ignoring never applies to what's tracked, so a committed file or folder a pattern added since matches goes with
    /// the folder it's in, as in git, while what's untracked beside it, or in it, stays.
    mod tracked {
        use super::*;

        #[test]
        fn a_tracked_file_matching_a_pattern_is_removed() -> Result<(), anyhow::Error> {
            let left = delete_tracked(&[".pvcsignore=*.log", "a/debug.log", "a/other.log", "a/f.txt"], "a", &["a", "a/debug.log", "a/f.txt"])?;
            assert_eq!(left, [".pvcsignore", "a/", "a/other.log"]);
            Ok(())
        }

        #[rstest]
        #[case::with_what_is_tracked(&["a/build/out.o", "a/build/sub/x.o"], &[".pvcsignore"])]
        #[case::empty(&["a/build/"], &[".pvcsignore"])]
        #[case::keeping_what_is_untracked(
            &["a/build/out.o", "a/build/other.o", "a/build/new/x.c", "a/build/sub/x.o", "a/build/sub/y.o"],
            &[".pvcsignore", "a/", "a/build/", "a/build/new/", "a/build/new/x.c", "a/build/other.o", "a/build/sub/", "a/build/sub/y.o"],
        )]
        fn a_tracked_folder_matching_a_pattern_is_removed(#[case] entries: &[&str], #[case] expected: &[&str]) -> Result<(), anyhow::Error> {
            let entries = [&[".pvcsignore=build/", "a/f.txt"][..], entries].concat();
            let tracked = ["a", "a/f.txt", "a/build", "a/build/out.o", "a/build/sub", "a/build/sub/x.o"];
            assert_eq!(delete_tracked(&entries, "a", &tracked)?, expected);
            Ok(())
        }

        #[rstest]
        #[case::only_tracked(&[], &[".pvcsignore"])]
        #[case::with_untracked(&["build/new.o"], &[".pvcsignore", "build/", "build/new.o"])]
        fn a_tracked_folder_given_that_matches_a_pattern(#[case] entries: &[&str], #[case] expected: &[&str]) -> Result<(), anyhow::Error> {
            let entries = [&[".pvcsignore=build/", "build/out.o"][..], entries].concat();
            assert_eq!(delete_tracked(&entries, "build", &["build", "build/out.o"])?, expected);
            Ok(())
        }

        /// The rules of a tracked `.pvcsignore` removed with the folder still decide what's kept in it.
        #[test]
        fn a_tracked_pvcsignore_in_it_still_counts() -> Result<(), anyhow::Error> {
            let left = delete_tracked(&["a/.pvcsignore=*.tmp", "a/f.tmp", "a/g.tmp", "a/sub/h.tmp"], "a", &["a", "a/.pvcsignore", "a/g.tmp"])?;
            assert_eq!(left, ["a/", "a/f.tmp", "a/sub/", "a/sub/h.tmp"]);
            Ok(())
        }

        #[test]
        fn tracked_paths_elsewhere_do_not_count() -> Result<(), anyhow::Error> {
            let left = delete_tracked(&[".pvcsignore=*.log", "a/x.log", "a/f.txt", "b/x.log"], "a", &["a", "a/f.txt", "b/x.log", "x.log"])?;
            assert_eq!(left, [".pvcsignore", "a/", "a/x.log", "b/", "b/x.log"]);
            Ok(())
        }
    }

    /// Callers check that something is there first.
    #[test]
    fn nothing_there_is_an_error() -> Result<(), anyhow::Error> {
        let dir = workspace(&[])?;
        let mut ignore = Ignore::with_case(dir.path(), Case::Sensitive);
        assert!(delete_file_entry_except_ignored(dir.path(), &mut ignore, &rp("missing"), &HashSet::new()).is_err());
        assert!(delete_file_entry_except_ignored(dir.path(), &mut ignore, &rp("missing/f.txt"), &HashSet::new()).is_err());
        Ok(())
    }

    /// A folder left with what's kept in it stays, but failing to remove one for any other reason is an error, not a
    /// folder quietly left behind. Here its own folder is read-only, so what's in it can go but it can't.
    #[cfg(unix)]
    #[test]
    fn a_folder_that_cant_be_removed_is_an_error() -> Result<(), anyhow::Error> {
        use std::{fs::Permissions, os::unix::fs::PermissionsExt};

        let dir = workspace(&["a/sub/f.txt"])?;
        let a = dir.path().join("a");
        std::fs::set_permissions(&a, Permissions::from_mode(0o555))?;
        // Permissions don't stop root (as in a container), and then there's nothing to check
        let result = match std::fs::write(a.join("probe"), "") {
            Ok(()) => None,
            Err(_) => {
                let mut ignore = Ignore::with_case(dir.path(), Case::Sensitive);
                Some(delete_file_entry_except_ignored(dir.path(), &mut ignore, &rp("a/sub"), &HashSet::new()))
            },
        };
        // So the folder can be cleaned up
        std::fs::set_permissions(&a, Permissions::from_mode(0o755))?;
        let Some(result) = result else { return Ok(()); };

        let err = result.expect_err("refused");
        let kind = err.downcast_ref::<std::io::Error>().map(std::io::Error::kind);
        assert_eq!(kind, Some(std::io::ErrorKind::PermissionDenied), "{err}");
        assert_eq!(on_disk(&dir)?, ["a/", "a/sub/"]);
        Ok(())
    }

    /// A link is removed, never followed, even to a folder outside the workspace. It's never a folder for the patterns
    /// either, as in git.
    #[cfg(unix)]
    mod links {
        use std::os::unix::fs::symlink;

        use super::*;

        fn outside() -> Result<TempDir, anyhow::Error> {
            let outside = TempDir::new()?;
            std::fs::create_dir(outside.path().join("folder"))?;
            std::fs::write(outside.path().join("folder/kept.txt"), "kept")?;
            std::fs::write(outside.path().join("folder/kept.tmp"), "kept")?;
            std::fs::write(outside.path().join("kept.txt"), "kept")?;
            Ok(outside)
        }

        fn assert_outside_kept(outside: &TempDir) -> Result<(), anyhow::Error> {
            assert_eq!(std::fs::read_to_string(outside.path().join("folder/kept.txt"))?, "kept");
            assert_eq!(std::fs::read_to_string(outside.path().join("folder/kept.tmp"))?, "kept");
            assert_eq!(std::fs::read_to_string(outside.path().join("kept.txt"))?, "kept");
            Ok(())
        }

        #[rstest]
        #[case::to_a_folder("folder")]
        #[case::to_a_file("kept.txt")]
        #[case::to_nothing("missing")]
        fn a_link_is_removed_and_not_followed(#[case] target: &str) -> Result<(), anyhow::Error> {
            let outside = outside()?;
            // Named to match a folder pattern, which a link isn't
            let dir = workspace(&[".pvcsignore=build/"])?;
            symlink(outside.path().join(target), dir.path().join("build"))?;
            delete_file_entry_except_ignored(dir.path(), &mut Ignore::with_case(dir.path(), Case::Sensitive), &rp("build"), &HashSet::new())?;
            assert_eq!(on_disk(&dir)?, [".pvcsignore"]);
            assert_outside_kept(&outside)
        }

        #[test]
        fn links_in_a_folder_are_removed_and_not_followed() -> Result<(), anyhow::Error> {
            let outside = outside()?;
            let dir = workspace(&[".pvcsignore=*.tmp\\nbuild/", "a/f.txt"])?;
            symlink(outside.path().join("folder"), dir.path().join("a/link"))?;
            symlink(outside.path().join("folder"), dir.path().join("a/build"))?;
            symlink(outside.path().join("kept.txt"), dir.path().join("a/file_link"))?;
            symlink(outside.path().join("missing"), dir.path().join("a/dangling"))?;
            delete_file_entry_except_ignored(dir.path(), &mut Ignore::with_case(dir.path(), Case::Sensitive), &rp("a"), &HashSet::new())?;
            assert_eq!(on_disk(&dir)?, [".pvcsignore"]);
            assert_outside_kept(&outside)
        }

        /// A link whose name is ignored stays, like an ignored file.
        #[test]
        fn an_ignored_link_stays() -> Result<(), anyhow::Error> {
            let outside = outside()?;
            let dir = workspace(&[".pvcsignore=*.tmp", "a/f.txt"])?;
            symlink(outside.path().join("folder"), dir.path().join("a/link.tmp"))?;
            delete_file_entry_except_ignored(dir.path(), &mut Ignore::with_case(dir.path(), Case::Sensitive), &rp("a"), &HashSet::new())?;
            assert_eq!(on_disk(&dir)?, [".pvcsignore", "a/", "a/link.tmp"]);
            assert_outside_kept(&outside)
        }
    }
}
