//! Splitting a file into blobs, as each place that does it on the client does it: `get_blob_ids` (what `refresh_pending`
//! and `rebuild_pending` compare with the committed blob IDs), `snapshot_entry` (which also keeps the blobs, for a
//! merge), and `to_blobs` in `client::commit` (what a commit sends). They must give the same blob IDs for the same file
//! and `BlobSize`: if they ever disagreed, every committed file would look changed. (`TestRepo`'s own split is checked
//! against `snapshot_entry` in its tests.)

use std::collections::HashSet;

use proptest::prelude::*;
use rstest::rstest;

use super::*;
use crate::{client::commit::to_blobs, testing::repo::TEST_BLOB_SIZE};

/// The blob size the server gives a new repository (`server/src/db/mod.rs`).
const SERVER_BLOB_SIZE: BlobSize = BlobSize { min: 1024, average: 512 * 1024, max: 10 * 1024 * 1024 };

/// `len` bytes that look random, the same each run.
fn noise(seed: &str, len: usize) -> Vec<u8> {
    let mut bytes = vec![0; len];
    blake3::Hasher::new().update(seed.as_bytes()).finalize_xof().fill(&mut bytes);
    bytes
}

/// Reads each blob back from `blobs_dir`.
fn read_blobs(blob_ids: &[BlobId], blobs_dir: &Path) -> Vec<Vec<u8>> {
    blob_ids.iter()
        .map(|blob_id| Blob::read(blob_id, blobs_dir).unwrap_or_else(|| panic!("blob {blob_id} wasn't kept")).bytes)
        .collect()
}

/// Writes `contents` to a file and splits it each way, checking that all three give the same blob IDs, that the blobs
/// `snapshot_entry` and `to_blobs` keep are the file's contents in order, and that no blob is bigger than `max` or,
/// but for the last, smaller than `min`. Returns the blobs.
fn split_each_way(contents: &[u8], blob_size: &BlobSize) -> Result<Vec<Vec<u8>>, anyhow::Error> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("file");
    fs::write(&path, contents)?;
    let (snapshot_blobs_dir, commit_blobs_dir) = (dir.path().join("snapshot blobs"), dir.path().join("commit blobs"));
    fs::create_dir(&snapshot_blobs_dir)?;
    fs::create_dir(&commit_blobs_dir)?;

    let pending_ids = get_blob_ids(&path, blob_size)?;
    let Some(FileEntry::File(snapshot_ids)) = snapshot_entry(&path, blob_size, &snapshot_blobs_dir)? else {
        panic!("snapshot_entry didn't give a file");
    };
    let commit_ids = to_blobs(&path, blob_size, &commit_blobs_dir, &mut HashSet::new(), &mut HashSet::new())?;
    assert_eq!(snapshot_ids, pending_ids, "snapshot_entry and get_blob_ids disagree");
    assert_eq!(commit_ids, pending_ids, "to_blobs and get_blob_ids disagree");

    let blobs = read_blobs(&commit_ids, &commit_blobs_dir);
    assert_eq!(read_blobs(&snapshot_ids, &snapshot_blobs_dir), blobs);
    assert_eq!(blobs.concat(), contents, "the blobs aren't the file");
    let lens = blobs.iter().map(Vec::len).collect::<Vec<_>>();
    assert!(lens.iter().all(|&len| len > 0 && len <= blob_size.max as usize), "blob lengths {lens:?}, max {}", blob_size.max);
    if let Some((_, all_but_last)) = lens.split_last() {
        assert!(all_but_last.iter().all(|&len| len >= blob_size.min as usize), "blob lengths {lens:?}, min {}", blob_size.min);
    }
    Ok(blobs)
}

#[test]
fn an_empty_file_has_no_blobs() -> Result<(), anyhow::Error> {
    assert_eq!(split_each_way(b"", &TEST_BLOB_SIZE)?, Vec::<Vec<u8>>::new());
    Ok(())
}

/// Lengths around `min` and `max` (64 and 1024), of bytes that never make a cut point, so where the cuts fall is
/// known.
#[rstest]
#[case::one_byte(1, 1)]
#[case::under_min(63, 1)]
#[case::min(64, 1)]
#[case::over_min(65, 1)]
#[case::max(1024, 1)]
#[case::one_over_max(1025, 2)]
#[case::max_and_a_half(1536, 2)]
#[case::ten_times_max(10 * 1024, 10)]
fn a_run_of_zeros_is_cut_only_at_max(#[case] len: usize, #[case] blob_count: usize) -> Result<(), anyhow::Error> {
    let blobs = split_each_way(&vec![0; len], &TEST_BLOB_SIZE)?;
    let lens = blobs.iter().map(Vec::len).collect::<Vec<_>>();
    let mut expected = vec![1024; len / 1024];
    if !len.is_multiple_of(1024) { expected.push(len % 1024); }
    assert_eq!((blobs.len(), lens), (blob_count, expected));
    Ok(())
}

#[test]
fn identical_blobs_are_listed_each_time() -> Result<(), anyhow::Error> {
    let blobs = split_each_way(&vec![0; 3 * 1024], &TEST_BLOB_SIZE)?;
    assert_eq!(blobs, vec![vec![0; 1024]; 3]);
    Ok(())
}

#[test]
fn varied_contents_are_cut_by_content() -> Result<(), anyhow::Error> {
    let blobs = split_each_way(&noise("varied", 20 * 1024), &TEST_BLOB_SIZE)?;
    // Cut only at max, 20 KiB would be 20 blobs of 1 KiB
    assert!(blobs.len() > 20, "{} blobs", blobs.len());
    assert!(blobs[..blobs.len() - 1].iter().any(|blob| blob.len() < 1024), "no cut before max");
    Ok(())
}

/// An edit only changes the blobs around it, which is what content-defined cuts are for.
#[test]
fn an_edit_in_the_middle_keeps_the_blobs_away_from_it() -> Result<(), anyhow::Error> {
    let mut contents = noise("edited", 20 * 1024);
    let before = split_each_way(&contents, &TEST_BLOB_SIZE)?;
    contents.splice(10 * 1024..10 * 1024, *b"inserted");
    let after = split_each_way(&contents, &TEST_BLOB_SIZE)?;

    assert_eq!((before[0].clone(), before.last()), (after[0].clone(), after.last()));
    let kept = before.iter().filter(|blob| after.contains(blob)).count();
    assert!(kept + 3 >= before.len(), "only {kept} of {} blobs kept", before.len());
    Ok(())
}

#[test]
fn the_servers_blob_size_cuts_a_file_bigger_than_max() -> Result<(), anyhow::Error> {
    let max = SERVER_BLOB_SIZE.max as usize;
    let lens = split_each_way(&vec![0; max + 1], &SERVER_BLOB_SIZE)?.iter().map(Vec::len).collect::<Vec<_>>();
    assert_eq!(lens, [max, 1]);
    Ok(())
}

#[test]
fn the_servers_blob_size_cuts_by_content() -> Result<(), anyhow::Error> {
    let blobs = split_each_way(&noise("server", 4 * 1024 * 1024), &SERVER_BLOB_SIZE)?;
    assert!(blobs.len() > 1, "{} blobs", blobs.len());
    Ok(())
}

/// A failed commit deletes the blobs `to_blobs` says it wrote, so a blob that was already kept mustn't be among them.
#[test]
fn to_blobs_lists_only_the_blobs_it_wrote() -> Result<(), anyhow::Error> {
    let dir = tempfile::tempdir()?;
    let blobs_dir = dir.path().join("blobs");
    fs::create_dir(&blobs_dir)?;
    let (first, second) = (dir.path().join("first"), dir.path().join("second"));
    let shared = noise("shared", 4 * 1024);
    fs::write(&first, &shared)?;
    fs::write(&second, [shared.as_slice(), &vec![0; 3 * 1024]].concat())?;
    let Some(FileEntry::File(first_ids)) = snapshot_entry(&first, &TEST_BLOB_SIZE, &blobs_dir)? else { panic!("not a file") };

    let (mut new_blob_ids, mut written_blob_ids) = (HashSet::new(), HashSet::new());
    let second_ids = to_blobs(&second, &TEST_BLOB_SIZE, &blobs_dir, &mut new_blob_ids, &mut written_blob_ids)?;

    // The shared part's last blob runs on into the zeros, which then make blobs of max
    let shared_len = first_ids.len() - 1;
    assert_eq!(second_ids[..shared_len], first_ids[..shared_len], "the shared part keeps its blobs");
    let zeros = BlobId::new(&[0; 1024]);
    assert!(second_ids.iter().filter(|&&blob_id| blob_id == zeros).count() >= 2, "{second_ids:?}");
    assert_eq!(new_blob_ids, second_ids.iter().copied().collect::<HashSet<_>>(), "every blob the file has");
    let not_kept = second_ids[shared_len..].iter().copied().filter(|blob_id| !first_ids.contains(blob_id)).collect::<HashSet<_>>();
    assert!(not_kept.contains(&zeros));
    assert_eq!(written_blob_ids, not_kept, "only the blobs that weren't kept already, each once");

    // Once more, into the same sets: nothing new, nothing written
    let again = to_blobs(&second, &TEST_BLOB_SIZE, &blobs_dir, &mut new_blob_ids, &mut written_blob_ids)?;
    assert_eq!((again, written_blob_ids), (second_ids.clone(), not_kept));

    // And with new sets, the same blobs but nothing written, since they're all kept now
    let (mut new_blob_ids, mut written_blob_ids) = (HashSet::new(), HashSet::new());
    to_blobs(&second, &TEST_BLOB_SIZE, &blobs_dir, &mut new_blob_ids, &mut written_blob_ids)?;
    assert_eq!((new_blob_ids, written_blob_ids), (second_ids.iter().copied().collect(), HashSet::new()));
    Ok(())
}

/// Any even sizes within `fastcdc`'s limits, which `StreamCDC::new` checks in debug builds.
fn blob_sizes() -> impl Strategy<Value = BlobSize> {
    (32..=128u32, 128..=512u32, 512..=1024u32)
        .prop_map(|(min, average, max)| BlobSize { min: 2 * min, average: 2 * average, max: 2 * max })
}

/// Random bytes, or runs of one byte, which only cut at `max`.
fn contents() -> impl Strategy<Value = Vec<u8>> {
    prop_oneof![
        prop::collection::vec(any::<u8>(), 0..8 * 1024),
        prop::collection::vec((any::<u8>(), 1..3 * 1024usize), 0..6)
            .prop_map(|runs| runs.into_iter().flat_map(|(byte, len)| std::iter::repeat_n(byte, len)).collect()),
    ]
}

proptest! {
    #[test]
    fn every_split_agrees(contents in contents(), blob_size in blob_sizes()) {
        split_each_way(&contents, &blob_size).map_err(|err| TestCaseError::fail(format!("{err:#}")))?;
    }
}
