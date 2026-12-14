//! `Ancestry`, the rows that make a commit's files a tree: each says a file or folder (`child_file_id`) is in a folder
//! (`parent_file_id`), and a commit's root folder is in `FileId::default()`. A file or folder a commit didn't change
//! keeps its `FileId` from the parent commit, with a second row under the new commit's folder if that folder changed,
//! so a `FileId` can be in several folders, one per commit.
//!
//! - `get_decendents`, every row under a folder.
//! - `get_at_path`, the row of a path in a commit's tree. `CommittedFile` holds each file's whole path, so the path is
//!   looked up one folder at a time by its whole path up to that folder.
//! - `get_working_root`, the root row of the commit a workspace works from.
//! - `get_hierarcy`, `get_at_path` for several paths.

use std::collections::{BTreeMap, HashMap, HashSet};

use common::{
    db::{
        branch::BranchId,
        commit::CommitId,
        file::FileId,
        committedfile::CommittedFile,
        manytomany::ancestry::Ancestry,
        onetomany::branchparents::Parent,
    },
    testing::{TestRepo, Tree, rp},
};
use rstest::rstest;
use uuid::Uuid;

/// Files and folders at three depths, with an empty folder and names that start the same.
fn first_tree() -> Tree {
    Tree::new()
        .file("a.txt", "a")
        .file("a.txt2", "a2")
        .file("b/c.txt", "c")
        .file("b/d/e.txt", "e")
        .dir("b/empty")
        .file("f/g.txt", "g")
}

/// A row as (folder, what's in it).
fn pair(ancestry: &Ancestry) -> (FileId, FileId) {
    (ancestry.parent_file_id, ancestry.child_file_id)
}

fn parent_path(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(parent_path, _)| parent_path)
}

/// Every row a commit's tree should have under its root: (folder, what's in it) for each path, by path.
async fn expected_rows(repo: &mut TestRepo, commit_id: CommitId) -> Result<BTreeMap<String, (FileId, FileId)>, anyhow::Error> {
    let root = repo.root_file_id(commit_id).await?;
    let file_ids = repo.file_ids(commit_id).await?;
    Ok(file_ids.iter()
        .map(|(path, file_id)| {
            let folder = match parent_path(path) {
                "" => root,
                folder_path => file_ids[folder_path],
            };
            (path.clone(), (folder, *file_id))
        })
        .collect())
}

/// The commit's root row, which `Ancestry::get_working_root` finds for it.
async fn root_row(repo: &mut TestRepo, commit_id: CommitId) -> Result<Ancestry, anyhow::Error> {
    let root = Ancestry::get_working_root(&mut repo.db, &Parent::Commit(commit_id)).await?;
    root.ok_or_else(|| anyhow::anyhow!("Commit {commit_id} has no root"))
}

/// `Ancestry::get_decendents`.
mod get_decendents {
    use super::*;

    async fn decendents(repo: &mut TestRepo, file_id: FileId) -> Result<Vec<Ancestry>, anyhow::Error> {
        let mut decendents = vec![];
        Ancestry::get_decendents(&mut repo.db, &file_id, &mut decendents).await?;
        Ok(decendents)
    }

    /// Each row comes after every row under it, so what's in a folder is listed before the folder.
    fn assert_after_what_is_under_it(decendents: &[Ancestry]) {
        for (i, ancestry) in decendents.iter().enumerate() {
            for (j, under) in decendents.iter().enumerate() {
                if under.parent_file_id == ancestry.child_file_id {
                    assert!(j < i, "{:?} is listed after the folder it's in, {:?}", pair(under), pair(ancestry));
                }
            }
        }
    }

    #[tokio::test]
    async fn a_commits_root_has_every_row_of_its_tree() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let c1 = repo.commit(repo.main, &first_tree()).await?;
        let root = repo.root_file_id(c1).await?;

        let decendents = decendents(&mut repo, root).await?;

        let expected = expected_rows(&mut repo, c1).await?.into_values().collect::<HashSet<_>>();
        assert_eq!(decendents.len(), expected.len(), "a row is listed more than once");
        assert_eq!(decendents.iter().map(pair).collect::<HashSet<_>>(), expected);
        assert_after_what_is_under_it(&decendents);
        Ok(())
    }

    #[tokio::test]
    async fn a_folder_has_only_the_rows_under_it() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let c1 = repo.commit(repo.main, &first_tree()).await?;
        let file_ids = repo.file_ids(c1).await?;

        let decendents = decendents(&mut repo, file_ids["b"]).await?;

        let expected = expected_rows(&mut repo, c1).await?;
        let expected = ["b/c.txt", "b/d", "b/d/e.txt", "b/empty"].map(|path| expected[path]);
        assert_eq!(decendents.iter().map(pair).collect::<HashSet<_>>(), HashSet::from(expected));
        assert_eq!(decendents.len(), 4);
        assert_after_what_is_under_it(&decendents);
        Ok(())
    }

    #[tokio::test]
    async fn an_empty_folder_a_file_and_a_missing_file_id_have_none() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let c1 = repo.commit(repo.main, &first_tree()).await?;
        let file_ids = repo.file_ids(c1).await?;

        assert!(decendents(&mut repo, file_ids["b/empty"]).await?.is_empty());
        assert!(decendents(&mut repo, file_ids["a.txt"]).await?.is_empty());
        assert!(decendents(&mut repo, FileId::new(&jiff::Timestamp::now())).await?.is_empty());
        Ok(())
    }

    #[tokio::test]
    async fn an_empty_commit_has_none() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let c1 = repo.commit(repo.main, &Tree::new()).await?;
        let root = repo.root_file_id(c1).await?;

        assert!(decendents(&mut repo, root).await?.is_empty());
        Ok(())
    }

    /// The rows are added to what the vector already holds.
    #[tokio::test]
    async fn rows_are_added_after_what_is_there() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let c1 = repo.commit(repo.main, &first_tree()).await?;
        let file_ids = repo.file_ids(c1).await?;
        let mut decendents = decendents(&mut repo, file_ids["f"]).await?;
        assert_eq!(decendents.len(), 1);

        Ancestry::get_decendents(&mut repo.db, &file_ids["b/d"], &mut decendents).await?;

        let expected = expected_rows(&mut repo, c1).await?;
        assert_eq!(decendents.iter().map(pair).collect::<Vec<_>>(), [expected["f/g.txt"], expected["b/d/e.txt"]]);
        Ok(())
    }

    /// A later commit's root reaches what it kept from its parent commit: folders it didn't change through their rows
    /// from the parent commit, the rest through new rows under its changed folders. Nothing of the parent commit's that
    /// it changed or deleted.
    #[tokio::test]
    async fn a_later_commit_has_its_own_tree() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let c1 = repo.commit(repo.main, &first_tree()).await?;
        let tree2 = first_tree().file("b/c.txt", "c changed").without("a.txt2").file("h/i.txt", "i");
        let c2 = repo.commit(repo.main, &tree2).await?;
        let (root1, root2) = (repo.root_file_id(c1).await?, repo.root_file_id(c2).await?);
        let (file_ids1, file_ids2) = (repo.file_ids(c1).await?, repo.file_ids(c2).await?);
        assert_eq!(file_ids1["f"], file_ids2["f"], "the fixture gave an unchanged folder a new FileId");
        assert_eq!(file_ids1["b/d"], file_ids2["b/d"], "the fixture gave an unchanged folder a new FileId");

        let decendents2 = decendents(&mut repo, root2).await?;
        let expected2 = expected_rows(&mut repo, c2).await?;
        assert_eq!(decendents2.len(), expected2.len(), "a row is listed more than once");
        assert_eq!(decendents2.iter().map(pair).collect::<HashSet<_>>(), expected2.values().copied().collect());
        assert_after_what_is_under_it(&decendents2);

        // The first commit's tree is still whole
        let decendents1 = decendents(&mut repo, root1).await?;
        let expected1 = expected_rows(&mut repo, c1).await?;
        assert_eq!(decendents1.iter().map(pair).collect::<HashSet<_>>(), expected1.values().copied().collect());

        // The unchanged folders' contents are the same rows in both
        assert_eq!(expected1["f/g.txt"], expected2["f/g.txt"]);
        assert_eq!(expected1["b/d/e.txt"], expected2["b/d/e.txt"]);
        // An unchanged folder in a changed one has a row under each commit's folder
        assert_ne!(expected1["b/d"], expected2["b/d"]);
        Ok(())
    }
}

/// `Ancestry::get_at_path`.
mod get_at_path {
    use super::*;

    async fn at_path(repo: &mut TestRepo, root: &Ancestry, path: &str) -> Result<Option<(FileId, FileId)>, anyhow::Error> {
        Ok(Ancestry::get_at_path(&mut repo.db, root, &rp(path)).await?.as_ref().map(pair))
    }

    #[tokio::test]
    async fn every_path_is_found() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let c1 = repo.commit(repo.main, &first_tree()).await?;
        let root = root_row(&mut repo, c1).await?;

        let expected = expected_rows(&mut repo, c1).await?;
        assert_eq!(expected.len(), 9);
        for (path, row) in expected {
            assert_eq!(at_path(&mut repo, &root, &path).await?, Some(row), "{path}");
        }
        Ok(())
    }

    /// An empty path is the root itself.
    #[tokio::test]
    async fn the_empty_path_is_the_root() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let c1 = repo.commit(repo.main, &first_tree()).await?;
        let root = root_row(&mut repo, c1).await?;

        assert_eq!(at_path(&mut repo, &root, "").await?, Some((FileId::default(), repo.root_file_id(c1).await?)));
        Ok(())
    }

    #[rstest]
    #[case::missing_file("x.txt")]
    #[case::missing_in_a_folder("b/x.txt")]
    #[case::missing_folder("x/c.txt")]
    #[case::missing_deep_in_a_folder("b/d/x/e.txt")]
    #[case::under_a_file("a.txt/x")]
    #[case::a_name_from_another_folder("b/g.txt")]
    #[case::the_start_of_a_name("a.tx")]
    #[case::the_end_of_a_path("c.txt")]
    #[case::other_case("B/C.txt")]
    #[case::trailing_slash("b/")]
    #[case::leading_slash("/b/c.txt")]
    #[case::leading_dot("./b/c.txt")]
    #[case::double_slash("b//c.txt")]
    #[case::backslash("b\\c.txt")]
    #[tokio::test]
    async fn a_path_not_in_the_tree_is_none(#[case] path: &str) -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let c1 = repo.commit(repo.main, &first_tree()).await?;
        let root = root_row(&mut repo, c1).await?;

        assert_eq!(at_path(&mut repo, &root, path).await?, None);
        Ok(())
    }

    #[tokio::test]
    async fn an_empty_commit_has_only_its_root() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let c1 = repo.commit(repo.main, &Tree::new()).await?;
        let root = root_row(&mut repo, c1).await?;

        assert_eq!(at_path(&mut repo, &root, "").await?, Some(pair(&root)));
        assert_eq!(at_path(&mut repo, &root, "a.txt").await?, None);
        Ok(())
    }

    /// Each commit's root finds its own tree: a file kept from the parent commit is found under the new commit's folder
    /// (with the same `FileId`), a changed one is its new `FileId`, a deleted one is gone, and the parent commit's root
    /// still finds what it had.
    #[tokio::test]
    async fn each_commits_root_finds_its_own_tree() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let c1 = repo.commit(repo.main, &first_tree()).await?;
        let tree2 = first_tree().file("b/c.txt", "c changed").without("a.txt2").file("h/i.txt", "i");
        let c2 = repo.commit(repo.main, &tree2).await?;
        let (root1, root2) = (root_row(&mut repo, c1).await?, root_row(&mut repo, c2).await?);
        let (expected1, expected2) = (expected_rows(&mut repo, c1).await?, expected_rows(&mut repo, c2).await?);

        for (path, row) in &expected1 {
            assert_eq!(at_path(&mut repo, &root1, path).await?, Some(*row), "{path} in the first commit");
        }
        for (path, row) in &expected2 {
            assert_eq!(at_path(&mut repo, &root2, path).await?, Some(*row), "{path} in the second commit");
        }
        assert_eq!(at_path(&mut repo, &root2, "a.txt2").await?, None);
        assert_eq!(at_path(&mut repo, &root1, "h/i.txt").await?, None);

        // Kept: the same file, in the second commit's root
        let (a1, a2) = (expected1["a.txt"], expected2["a.txt"]);
        assert_eq!(a1.1, a2.1);
        assert_eq!(a2.0, root2.child_file_id);
        // Changed: a new file
        assert_ne!(expected1["b/c.txt"].1, expected2["b/c.txt"].1);
        Ok(())
    }

    /// A rename gives the file a new `FileId` at its new path, and nothing is left at the old one.
    #[tokio::test]
    async fn a_renamed_file_is_at_its_new_path() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        repo.commit(repo.main, &first_tree()).await?;
        let c2 = repo.commit(repo.main, &first_tree().without("b/d/e.txt").file("b/e.txt", "e")).await?;
        let root2 = root_row(&mut repo, c2).await?;
        let expected2 = expected_rows(&mut repo, c2).await?;

        assert_eq!(at_path(&mut repo, &root2, "b/e.txt").await?, Some(expected2["b/e.txt"]));
        assert_eq!(at_path(&mut repo, &root2, "b/d/e.txt").await?, None);
        assert_eq!(at_path(&mut repo, &root2, "b/d").await?, Some(expected2["b/d"]));
        Ok(())
    }

    /// Paths are looked up from a commit's root: from any other row, nothing is found but that row itself.
    #[rstest]
    #[case::whole_path("b/c.txt")]
    #[case::path_in_the_folder("c.txt")]
    #[tokio::test]
    async fn from_a_folder_nothing_is_found(#[case] path: &str) -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let c1 = repo.commit(repo.main, &first_tree()).await?;
        let root = root_row(&mut repo, c1).await?;
        let folder = Ancestry::get_at_path(&mut repo.db, &root, &rp("b")).await?
            .ok_or_else(|| anyhow::anyhow!("b not found"))?;

        assert_eq!(at_path(&mut repo, &folder, path).await?, None);
        assert_eq!(at_path(&mut repo, &folder, "").await?, Some(pair(&folder)));
        Ok(())
    }

    /// A row in the way whose `CommittedFile` is gone is an error, not a path that isn't there.
    #[tokio::test]
    async fn a_row_with_no_committed_file_is_an_error() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let c1 = repo.commit(repo.main, &first_tree()).await?;
        let root = root_row(&mut repo, c1).await?;
        let file_ids = repo.file_ids(c1).await?;
        CommittedFile::filter_by_file_id(file_ids["b"]).delete().exec(&mut repo.db).await?;

        assert!(Ancestry::get_at_path(&mut repo.db, &root, &rp(&"b/c.txt".to_owned())).await.is_err());
        Ok(())
    }
}

/// `Ancestry::get_working_root`.
mod get_working_root {
    use super::*;

    async fn working_root(repo: &mut TestRepo, parent: Parent) -> Result<Option<(FileId, FileId)>, anyhow::Error> {
        Ok(Ancestry::get_working_root(&mut repo.db, &parent).await?.as_ref().map(pair))
    }

    /// The commit's root row, which is in `FileId::default()`.
    async fn root_of(repo: &mut TestRepo, commit_id: CommitId) -> Result<Option<(FileId, FileId)>, anyhow::Error> {
        Ok(Some((FileId::default(), repo.root_file_id(commit_id).await?)))
    }

    #[tokio::test]
    async fn a_commit_gives_its_root() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        let c1 = repo.commit(main, &first_tree()).await?;
        let c2 = repo.commit(main, &first_tree().file("a.txt", "a changed")).await?;

        assert_eq!(working_root(&mut repo, Parent::Commit(c1)).await?, root_of(&mut repo, c1).await?);
        assert_eq!(working_root(&mut repo, Parent::Commit(c2)).await?, root_of(&mut repo, c2).await?);
        Ok(())
    }

    #[tokio::test]
    async fn an_empty_commit_gives_its_root() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let c1 = repo.commit(repo.main, &Tree::new()).await?;

        assert_eq!(working_root(&mut repo, Parent::Commit(c1)).await?, root_of(&mut repo, c1).await?);
        Ok(())
    }

    #[tokio::test]
    async fn a_branch_with_no_commits_gives_none() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        let feature = repo.branch("feature", Parent::Branch(main)).await?;

        assert_eq!(working_root(&mut repo, Parent::Branch(main)).await?, None);
        assert_eq!(working_root(&mut repo, Parent::Branch(feature)).await?, None);
        Ok(())
    }

    /// A workspace is on a branch only until the branch has commits, and a commit from the branch itself is its first,
    /// so a branch gives the root of the commit it starts from, not its latest: none for the root branch.
    #[tokio::test]
    async fn a_branch_with_commits_gives_where_it_starts_from() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        let c1 = repo.commit(main, &first_tree()).await?;
        let feature = repo.branch("feature", Parent::Commit(c1)).await?;
        repo.commit(feature, &first_tree().file("a.txt", "feature")).await?;
        repo.commit(main, &first_tree().file("a.txt", "main")).await?;

        assert_eq!(working_root(&mut repo, Parent::Branch(main)).await?, None);
        assert_eq!(working_root(&mut repo, Parent::Branch(feature)).await?, root_of(&mut repo, c1).await?);
        Ok(())
    }

    #[tokio::test]
    async fn a_branch_made_from_a_commit_gives_its_root() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        let c1 = repo.commit(main, &first_tree()).await?;
        repo.commit(main, &first_tree().file("a.txt", "a changed")).await?;
        let feature = repo.branch("feature", Parent::Commit(c1)).await?;

        assert_eq!(working_root(&mut repo, Parent::Branch(feature)).await?, root_of(&mut repo, c1).await?);
        Ok(())
    }

    /// Through branches made from branches, back to the commit the first was made from.
    #[tokio::test]
    async fn a_branch_of_a_branch_gives_the_root_it_was_made_from() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        let c1 = repo.commit(main, &first_tree()).await?;
        let feature = repo.branch("feature", Parent::Commit(c1)).await?;
        let fix = repo.branch("fix", Parent::Branch(feature)).await?;
        let deeper = repo.branch("deeper", Parent::Branch(fix)).await?;

        assert_eq!(working_root(&mut repo, Parent::Branch(fix)).await?, root_of(&mut repo, c1).await?);
        assert_eq!(working_root(&mut repo, Parent::Branch(deeper)).await?, root_of(&mut repo, c1).await?);
        Ok(())
    }

    /// A branch of the root branch starts from nothing, even after the root branch has commits.
    #[tokio::test]
    async fn a_branch_of_the_root_branch_gives_none() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        let feature = repo.branch("feature", Parent::Branch(main)).await?;
        repo.commit(main, &first_tree()).await?;

        assert_eq!(working_root(&mut repo, Parent::Branch(feature)).await?, None);
        Ok(())
    }

    /// A missing or deleted branch has no `BranchParents` row, so it reads as starting from nothing.
    #[tokio::test]
    async fn a_missing_or_deleted_branch_gives_none() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        let c1 = repo.commit(main, &first_tree()).await?;
        let feature = repo.branch("feature", Parent::Commit(c1)).await?;
        repo.delete_branch(feature).await?;

        assert_eq!(working_root(&mut repo, Parent::Branch(feature)).await?, None);
        assert_eq!(working_root(&mut repo, Parent::Branch(BranchId(Uuid::from_u128(1)))).await?, None);
        Ok(())
    }

    /// A branch made from a commit that was then deleted starts from nothing (the server doesn't let that commit go).
    #[tokio::test]
    async fn a_branch_made_from_a_deleted_commit_gives_none() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        let c1 = repo.commit(main, &first_tree()).await?;
        let feature = repo.branch("feature", Parent::Commit(c1)).await?;
        repo.delete_commit(c1).await?;

        assert_eq!(working_root(&mut repo, Parent::Branch(feature)).await?, None);
        Ok(())
    }

    #[tokio::test]
    async fn a_missing_commit_is_an_error() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        repo.commit(repo.main, &first_tree()).await?;

        let err = working_root(&mut repo, Parent::Commit(CommitId(99))).await.unwrap_err();
        assert_eq!(err.to_string(), "Commit CommitId(99) does not exist");
        Ok(())
    }

    #[tokio::test]
    async fn a_deleted_commit_is_an_error() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        repo.commit(main, &first_tree()).await?;
        let c2 = repo.commit(main, &first_tree().file("a.txt", "a changed")).await?;
        repo.delete_commit(c2).await?;

        let err = working_root(&mut repo, Parent::Commit(c2)).await.unwrap_err();
        assert_eq!(err.to_string(), format!("Commit {c2:?} does not exist"));
        Ok(())
    }

    /// A commit whose root has no row in `FileId::default()` is an error, from a commit or a branch made from it.
    #[tokio::test]
    async fn a_root_with_no_row_is_an_error() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        let c1 = repo.commit(main, &first_tree()).await?;
        let feature = repo.branch("feature", Parent::Commit(c1)).await?;
        let root = repo.root_file_id(c1).await?;
        Ancestry::filter_by_parent_file_id_and_child_file_id(FileId::default(), root).delete().exec(&mut repo.db).await?;

        let message = format!("Ancestry {root:?} does not exist");
        assert_eq!(working_root(&mut repo, Parent::Commit(c1)).await.unwrap_err().to_string(), message);
        assert_eq!(working_root(&mut repo, Parent::Branch(feature)).await.unwrap_err().to_string(), message);
        Ok(())
    }
}

/// `Ancestry::get_hierarcy`.
mod get_hierarcy {
    use super::*;

    async fn hierarchy(repo: &mut TestRepo, root: &Ancestry, paths: &[&str]) -> Result<HashMap<String, (FileId, FileId)>, anyhow::Error> {
        let paths = paths.iter().map(|path| rp(path)).collect();
        Ok(Ancestry::get_hierarcy(&mut repo.db, root, &paths).await?
            .into_iter()
            .map(|(path, ancestry)| (path.to_slash(), pair(&ancestry)))
            .collect())
    }

    /// Each path that's in the tree maps to its row; the others are left out.
    #[tokio::test]
    async fn the_paths_in_the_tree_map_to_their_rows() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let c1 = repo.commit(repo.main, &first_tree()).await?;
        let root = root_row(&mut repo, c1).await?;
        let expected = expected_rows(&mut repo, c1).await?;

        let found = hierarchy(&mut repo, &root, &["a.txt", "b/d/e.txt", "b/empty", "x.txt", "b/x/y.txt", ""]).await?;

        assert_eq!(found, HashMap::from([
            ("a.txt".to_owned(), expected["a.txt"]),
            ("b/d/e.txt".to_owned(), expected["b/d/e.txt"]),
            ("b/empty".to_owned(), expected["b/empty"]),
            (String::new(), pair(&root)),
        ]));
        Ok(())
    }

    #[tokio::test]
    async fn every_path_of_the_tree() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let c1 = repo.commit(repo.main, &first_tree()).await?;
        let root = root_row(&mut repo, c1).await?;
        let expected = expected_rows(&mut repo, c1).await?;

        let paths = expected.keys().map(String::as_str).collect::<Vec<_>>();
        let found = hierarchy(&mut repo, &root, &paths).await?;

        assert_eq!(found, expected.into_iter().collect());
        Ok(())
    }

    #[tokio::test]
    async fn no_paths_or_none_in_the_tree_give_nothing() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let c1 = repo.commit(repo.main, &first_tree()).await?;
        let root = root_row(&mut repo, c1).await?;

        assert!(hierarchy(&mut repo, &root, &[]).await?.is_empty());
        assert!(hierarchy(&mut repo, &root, &["x.txt", "b/x"]).await?.is_empty());
        Ok(())
    }

    /// The paths are looked up in the given root's tree, as committing looks up new paths in the commit it follows.
    #[tokio::test]
    async fn the_paths_are_looked_up_in_the_roots_tree() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        let c1 = repo.commit(main, &first_tree()).await?;
        let c2 = repo.commit(main, &first_tree().without("a.txt2").file("b/c.txt", "c changed")).await?;
        let root1 = root_row(&mut repo, c1).await?;
        let expected1 = expected_rows(&mut repo, c1).await?;
        let expected2 = expected_rows(&mut repo, c2).await?;

        let found = hierarchy(&mut repo, &root1, &["a.txt2", "b/c.txt"]).await?;

        assert_eq!(found, HashMap::from([
            ("a.txt2".to_owned(), expected1["a.txt2"]),
            ("b/c.txt".to_owned(), expected1["b/c.txt"]),
        ]));
        assert_ne!(found["b/c.txt"], expected2["b/c.txt"]);
        Ok(())
    }

    /// An error looking up one path is the whole result.
    #[tokio::test]
    async fn an_error_for_one_path_is_an_error() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let c1 = repo.commit(repo.main, &first_tree()).await?;
        let root = root_row(&mut repo, c1).await?;
        let file_ids = repo.file_ids(c1).await?;
        CommittedFile::filter_by_file_id(file_ids["f"]).delete().exec(&mut repo.db).await?;

        assert!(hierarchy(&mut repo, &root, &["a.txt", "f/g.txt"]).await.is_err());
        Ok(())
    }
}
