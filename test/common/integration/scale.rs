//! Trees at sizes that stress how `find_changes`, `find_diffs`, `find_entries` and the `Ancestry` lookups read a
//! repository.
//!
//! - **Wide**: a folder's paths and entries are looked up in batches of 100 (`IN_LIST_CHUNK_SIZE` in `db/diff.rs`), so
//!   folders with 99, 100, 101 and 250 changed entries check that nothing is lost or doubled at a batch's edge.
//! - **Deep**: a tree [`DEPTH`] folders deep, which each function has to go through without running out of stack. A
//!   function that recursed once per folder (as `find_diffs`, `get_decendents` and `get_at_path` did) overflowed a
//!   2 MiB stack at a few hundred folders in debug builds, and at under [`DEPTH`] in release builds. An overflow aborts
//!   the test's process rather than failing it, which nextest reports as `SIGABRT`.

use std::collections::{BTreeMap, HashSet};

use common::{
    db::{
        blob::BlobId,
        commit::CommitId,
        diff::{Rename, TreeChanges, find_changes, find_diffs, find_entries},
        file::{FileEntry, FileId},
        manytomany::ancestry::Ancestry,
    },
    paths::RepoPath,
    testing::{TestRepo, Tree, rp},
};
use rstest::rstest;

/// The entry a small file's contents commit as: one blob, since it's smaller than the test blob size.
fn file_entry(contents: &str) -> FileEntry {
    FileEntry::File(vec![BlobId::new(contents.as_bytes())])
}

/// The paths `find_diffs` gives, sorted, since it lists them in no particular order.
fn sorted_paths(writes: &[(RepoPath, FileEntry)]) -> Vec<RepoPath> {
    let mut paths = writes.iter().map(|(path, _)| path.clone()).collect::<Vec<_>>();
    paths.sort();
    paths
}

mod wide {
    use super::*;

    /// `n` files in `dir`, named so they sort by number.
    fn names(n: usize) -> Vec<RepoPath> {
        (0..n).map(|i| rp(&format!("dir/{i:03}.txt"))).collect()
    }

    /// `dir` with a file that never changes and `n` numbered files whose contents are `{prefix}{i}`.
    fn tree(n: usize, prefix: &str) -> Tree {
        names(n).iter().enumerate().fold(Tree::new().file("dir/unchanged.txt", "u"), |tree, (i, name)| tree.file(&name.to_slash(), format!("{prefix}{i}")))
    }

    /// Commits `before` and then `after` on `main`, giving the repository and the two commits' roots.
    async fn two_commits(before: &Tree, after: &Tree) -> Result<(TestRepo, FileId, FileId), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let c1 = repo.commit(repo.main, before).await?;
        let c2 = repo.commit(repo.main, after).await?;
        let (root1, root2) = (repo.root_file_id(c1).await?, repo.root_file_id(c2).await?);
        Ok((repo, root1, root2))
    }

    async fn changes(before: &Tree, after: &Tree, renames: &[Rename]) -> Result<TreeChanges, anyhow::Error> {
        let (mut repo, root1, root2) = two_commits(before, after).await?;
        find_changes(&mut repo.db, Some(root1), Some(root2), renames).await
    }

    /// `find_diffs` from `before` to `after`, as (deletes sorted, writes sorted by path).
    async fn diffs(before: &Tree, after: &Tree) -> Result<(Vec<RepoPath>, Vec<(RepoPath, FileEntry)>), anyhow::Error> {
        let (mut repo, root1, root2) = two_commits(before, after).await?;
        let (mut delete, mut write) = (vec![], vec![]);
        find_diffs(&mut repo.db, &mut delete, &mut write, Some(root1), Some(root2)).await?;
        delete.sort();
        write.sort_by(|(path1, _), (path2, _)| path1.cmp(path2));
        Ok((delete, write))
    }

    mod find_changes {
        use super::*;

        #[rstest]
        #[tokio::test]
        async fn added(#[values(99, 100, 101, 250)] n: usize) -> Result<(), anyhow::Error> {
            let changes = changes(&tree(0, ""), &tree(n, ""), &[]).await?;
            assert_eq!(changes, TreeChanges { added: names(n), ..TreeChanges::default() });
            Ok(())
        }

        #[rstest]
        #[tokio::test]
        async fn deleted(#[values(99, 100, 101, 250)] n: usize) -> Result<(), anyhow::Error> {
            let changes = changes(&tree(n, ""), &tree(0, ""), &[]).await?;
            assert_eq!(changes, TreeChanges { deleted: names(n), ..TreeChanges::default() });
            Ok(())
        }

        /// Each changed file is looked up on both sides, so twice as many as there are files.
        #[rstest]
        #[tokio::test]
        async fn changed(#[values(99, 100, 101, 250)] n: usize) -> Result<(), anyhow::Error> {
            let changes = changes(&tree(n, ""), &tree(n, "changed "), &[]).await?;
            assert_eq!(changes, TreeChanges { changed: names(n), ..TreeChanges::default() });
            Ok(())
        }

        #[rstest]
        #[tokio::test]
        async fn renamed(#[values(99, 100, 101, 250)] n: usize) -> Result<(), anyhow::Error> {
            let after = names(n).iter().enumerate()
                .fold(tree(0, ""), |tree, (i, name)| tree.file(&name.to_slash().replace(".txt", ".moved"), i.to_string()));
            let renames = names(n).iter().map(|name| Rename { new_path: rp(&name.to_slash().replace(".txt", ".moved")), old_path: name.clone() }).collect::<Vec<_>>();

            let changes = changes(&tree(n, ""), &after, &renames).await?;
            assert_eq!(changes, TreeChanges { renamed: renames, ..TreeChanges::default() });
            Ok(())
        }

        /// Added, deleted and changed files in one folder, `n` of each.
        #[rstest]
        #[tokio::test]
        async fn all_at_once(#[values(99, 100, 101, 250)] n: usize) -> Result<(), anyhow::Error> {
            let (deleted, changed) = (names(2 * n)[..n].to_vec(), names(2 * n)[n..].to_vec());
            let added = (0..n).map(|i| rp(&format!("dir/{i:03}.new"))).collect::<Vec<_>>();
            let after = changed.iter().chain(&added)
                .fold(Tree::new().file("dir/unchanged.txt", "u"), |tree, name| tree.file(&name.to_slash(), "changed"));

            let changes = changes(&tree(2 * n, ""), &after, &[]).await?;
            assert_eq!(changes, TreeChanges { changed, added, deleted, ..TreeChanges::default() });
            Ok(())
        }
    }

    mod find_diffs {
        use super::*;

        #[rstest]
        #[tokio::test]
        async fn added(#[values(99, 100, 101, 250)] n: usize) -> Result<(), anyhow::Error> {
            let (delete, write) = diffs(&tree(0, ""), &tree(n, "")).await?;
            assert_eq!(delete, Vec::<RepoPath>::new());
            let expected = names(n).into_iter().enumerate().map(|(i, name)| (name, file_entry(&i.to_string()))).collect::<Vec<_>>();
            assert_eq!(write, expected);
            Ok(())
        }

        #[rstest]
        #[tokio::test]
        async fn deleted(#[values(99, 100, 101, 250)] n: usize) -> Result<(), anyhow::Error> {
            let (delete, write) = diffs(&tree(n, ""), &tree(0, "")).await?;
            assert_eq!(delete, names(n));
            assert_eq!(write, vec![]);
            Ok(())
        }

        #[rstest]
        #[tokio::test]
        async fn changed(#[values(99, 100, 101, 250)] n: usize) -> Result<(), anyhow::Error> {
            let (delete, write) = diffs(&tree(n, ""), &tree(n, "changed ")).await?;
            assert_eq!(delete, Vec::<RepoPath>::new());
            let expected = names(n).into_iter().enumerate().map(|(i, name)| (name, file_entry(&format!("changed {i}")))).collect::<Vec<_>>();
            assert_eq!(write, expected);
            Ok(())
        }

        /// A folder of `n` files added under a folder, all written through the folder's descendants.
        #[rstest]
        #[tokio::test]
        async fn a_folder_added(#[values(99, 100, 101, 250)] n: usize) -> Result<(), anyhow::Error> {
            let (delete, write) = diffs(&Tree::new().file("other.txt", "o"), &tree(n, "").file("other.txt", "o")).await?;
            assert_eq!(delete, Vec::<RepoPath>::new());
            let mut expected = names(n);
            expected.extend([rp("dir"), rp("dir/unchanged.txt")]);
            expected.sort();
            assert_eq!(sorted_paths(&write), expected);
            Ok(())
        }
    }

    /// `find_entries` for `n` of a folder's files, and the folder.
    #[rstest]
    #[tokio::test]
    async fn find_entries_finds_each(#[values(99, 100, 101, 250)] n: usize) -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let c1 = repo.commit(repo.main, &tree(n, "")).await?;
        let root = repo.root_file_id(c1).await?;
        let mut paths = names(n).into_iter().collect::<HashSet<_>>();
        paths.insert(rp("dir"));

        let entries = find_entries(&mut repo.db, Some(root), &paths).await?;
        let mut expected = names(n).into_iter().enumerate().map(|(i, name)| (name, file_entry(&i.to_string()))).collect::<BTreeMap<_, _>>();
        expected.insert(rp("dir"), FileEntry::Directory);
        assert_eq!(entries.into_iter().collect::<BTreeMap<_, _>>(), expected);
        Ok(())
    }
}

mod deep {
    use super::*;

    /// How many folders deep the trees are: 2,048 folders named `d`, so the deepest file's path is just over 4,096 bytes,
    /// Linux's longest path (`PATH_MAX`). Windows (260 unless long paths are turned on) and macOS (1,024) allow less. Every
    /// path is stored whole in its `CommittedFile` row, so a tree's paths take space growing with the square of its depth.
    const DEPTH: usize = 2048;

    /// The size of a tokio worker thread's stack, which the server, the GUI and `cmd` all run these functions on.
    const STACK_SIZE: usize = 2 * 1024 * 1024;

    /// The path of the folder `depth` folders down.
    fn folder(depth: usize) -> RepoPath {
        vec!["d"; depth].into_iter().collect()
    }

    /// The file at the bottom of the tree.
    fn deepest_file() -> RepoPath {
        folder(DEPTH).join("f.txt")
    }

    /// Runs `future` to its end on a new thread with a tokio worker's stack, and gives back what it gives.
    fn on_worker_stack<T: Send + 'static>(future: impl Future<Output = Result<T, anyhow::Error>> + Send + 'static) -> Result<T, anyhow::Error> {
        let thread = std::thread::Builder::new()
            .stack_size(STACK_SIZE)
            .spawn(move || tokio::runtime::Builder::new_current_thread().enable_all().build()?.block_on(future))?;
        thread.join().unwrap_or_else(|panic| std::panic::resume_unwind(panic))
    }

    struct DeepRepo {
        repo: TestRepo,
        /// A commit with a file at the top and nothing deep.
        shallow: CommitId,
        /// The next commit, which adds the deep folders with a file at the bottom.
        deep: CommitId,
    }

    impl DeepRepo {
        async fn new() -> Result<Self, anyhow::Error> {
            let mut repo = TestRepo::new().await?;
            let shallow = repo.commit(repo.main, &Tree::new().file("a.txt", "a")).await?;
            let deep = repo.commit(repo.main, &Tree::new().file("a.txt", "a").file(&deepest_file().to_slash(), "f")).await?;
            Ok(DeepRepo { repo, shallow, deep })
        }

        /// Commits the deepest file changed, which changes every folder above it.
        async fn change_deepest_file(&mut self) -> Result<CommitId, anyhow::Error> {
            let tree = Tree::new().file("a.txt", "a").file(&deepest_file().to_slash(), "changed");
            self.repo.commit(self.repo.main, &tree).await
        }

        async fn root(&mut self, commit_id: CommitId) -> Result<FileId, anyhow::Error> {
            self.repo.root_file_id(commit_id).await
        }

        async fn root_row(&mut self, commit_id: CommitId) -> Result<Ancestry, anyhow::Error> {
            let root = self.root(commit_id).await?;
            Ancestry::filter_by_parent_file_id_and_child_file_id(FileId::ROOT_PARENT, root).first().exec(&mut self.repo.db).await?
                .ok_or_else(|| anyhow::anyhow!("No root row"))
        }
    }

    /// Every path the deep folders add: each folder, then the file.
    fn deep_paths() -> Vec<RepoPath> {
        let mut paths = (1..=DEPTH).map(folder).collect::<Vec<_>>();
        paths.push(deepest_file());
        paths.sort();
        paths
    }

    #[test]
    fn find_changes_adds_and_deletes_a_deep_folder() -> Result<(), anyhow::Error> {
        on_worker_stack(async {
            let mut deep = DeepRepo::new().await?;
            let (shallow, deep_root) = (deep.root(deep.shallow).await?, deep.root(deep.deep).await?);
            let folders = (1..=DEPTH).map(folder).collect::<HashSet<_>>();

            let added = find_changes(&mut deep.repo.db, Some(shallow), Some(deep_root), &[]).await?;
            assert_eq!(added, TreeChanges { added: deep_paths(), dir_paths: folders.clone(), ..TreeChanges::default() });

            let deleted = find_changes(&mut deep.repo.db, Some(deep_root), Some(shallow), &[]).await?;
            assert_eq!(deleted, TreeChanges { deleted: deep_paths(), dir_paths: folders, ..TreeChanges::default() });
            Ok(())
        })
    }

    #[test]
    fn find_changes_finds_a_change_at_the_bottom() -> Result<(), anyhow::Error> {
        on_worker_stack(async {
            let mut deep = DeepRepo::new().await?;
            let changed = deep.change_deepest_file().await?;
            let (from, to) = (deep.root(deep.deep).await?, deep.root(changed).await?);

            let changes = find_changes(&mut deep.repo.db, Some(from), Some(to), &[]).await?;
            assert_eq!(changes, TreeChanges { changed: vec![deepest_file()], ..TreeChanges::default() });
            Ok(())
        })
    }

    #[test]
    fn find_diffs_writes_and_deletes_a_deep_folder() -> Result<(), anyhow::Error> {
        on_worker_stack(async {
            let mut deep = DeepRepo::new().await?;
            let (shallow, deep_root) = (deep.root(deep.shallow).await?, deep.root(deep.deep).await?);

            let (mut delete, mut write) = (vec![], vec![]);
            find_diffs(&mut deep.repo.db, &mut delete, &mut write, Some(shallow), Some(deep_root)).await?;
            assert_eq!(delete, Vec::<RepoPath>::new());
            assert_eq!(sorted_paths(&write), deep_paths());

            // Only the topmost folder is deleted, which takes everything under it
            let (mut delete, mut write) = (vec![], vec![]);
            find_diffs(&mut deep.repo.db, &mut delete, &mut write, Some(deep_root), Some(shallow)).await?;
            assert_eq!(delete, ["d"]);
            assert_eq!(write, vec![]);
            Ok(())
        })
    }

    /// Every folder above the file has changed, so `find_diffs` goes through each of them.
    #[test]
    fn find_diffs_finds_a_change_at_the_bottom() -> Result<(), anyhow::Error> {
        on_worker_stack(async {
            let mut deep = DeepRepo::new().await?;
            let changed = deep.change_deepest_file().await?;
            let (from, to) = (deep.root(deep.deep).await?, deep.root(changed).await?);

            let (mut delete, mut write) = (vec![], vec![]);
            find_diffs(&mut deep.repo.db, &mut delete, &mut write, Some(from), Some(to)).await?;
            assert_eq!(delete, Vec::<RepoPath>::new());
            assert_eq!(write, vec![(deepest_file(), file_entry("changed"))]);
            Ok(())
        })
    }

    #[test]
    fn find_entries_at_the_bottom() -> Result<(), anyhow::Error> {
        on_worker_stack(async {
            let mut deep = DeepRepo::new().await?;
            let root = deep.root(deep.deep).await?;
            let paths = HashSet::from([deepest_file(), folder(DEPTH), folder(DEPTH / 2)]);

            let entries = find_entries(&mut deep.repo.db, Some(root), &paths).await?;
            let expected = BTreeMap::from([
                (deepest_file(), file_entry("f")),
                (folder(DEPTH), FileEntry::Directory),
                (folder(DEPTH / 2), FileEntry::Directory),
            ]);
            assert_eq!(entries.into_iter().collect::<BTreeMap<_, _>>(), expected);
            Ok(())
        })
    }

    /// Every row under the root, the deepest file's first, since each row comes after the rows under it.
    #[test]
    fn get_decendents_of_a_deep_tree() -> Result<(), anyhow::Error> {
        on_worker_stack(async {
            let mut deep = DeepRepo::new().await?;
            let root = deep.root(deep.deep).await?;
            let file_ids = deep.repo.file_ids(deep.deep).await?;

            let mut rows = vec![];
            Ancestry::get_decendents(&mut deep.repo.db, &root, &mut rows).await?;
            let children = rows.iter().map(|row| row.child_file_id).collect::<Vec<_>>();
            assert_eq!(children.iter().copied().collect::<HashSet<_>>(), file_ids.values().copied().collect::<HashSet<_>>());
            assert_eq!(children.len(), file_ids.len(), "a row was given more than once");
            let deep_chain = (1..=DEPTH).rev().map(|depth| file_ids[&folder(depth).to_slash()]);
            let expected_order = std::iter::once(file_ids[&deepest_file().to_slash()]).chain(deep_chain).collect::<Vec<_>>();
            assert_eq!(children.into_iter().filter(|file_id| *file_id != file_ids["a.txt"]).collect::<Vec<_>>(), expected_order);
            Ok(())
        })
    }

    #[test]
    fn get_at_path_at_the_bottom() -> Result<(), anyhow::Error> {
        on_worker_stack(async {
            let mut deep = DeepRepo::new().await?;
            let root = deep.root_row(deep.deep).await?;
            let file_ids = deep.repo.file_ids(deep.deep).await?;

            for path in [deepest_file(), folder(DEPTH), folder(DEPTH / 2), rp("d")] {
                let found = Ancestry::get_at_path(&mut deep.repo.db, &root, &path).await?;
                assert_eq!(found.map(|row| row.child_file_id), Some(file_ids[&path.to_slash()]), "at {} folders deep", path.len() - 1);
            }
            let missing = folder(DEPTH).join("missing.txt");
            assert_eq!(Ancestry::get_at_path(&mut deep.repo.db, &root, &missing).await?, None);
            Ok(())
        })
    }
}
