//! A workspace's blob store (`Blob::{read, write, write_if_new}`, `BlobId::delete`), and writing and deleting the
//! files and folders of commits from it (`write_file_entry`, `delete_file_entry`). Each test works in its own temporary
//! folder.

use std::path::PathBuf;

use common::{
    db::{
        blob::{Blob, BlobId},
        file::FileEntry,
    },
    paths::{delete_file_entry, write_file_entry},
};
use rstest::rstest;
use tempfile::TempDir;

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
