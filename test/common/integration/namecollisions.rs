//! `find_name_collisions`, the names a new commit's tree holds that some file system reads as one name (`Readme.md`
//! and `README.md`, `é` as one code point and as two), which the server refuses: a workspace on macOS or Windows
//! could only write one of them. Only names new since the parent commit are checked, in the folders that differ from
//! it, so a commit is never refused for a collision its parent already had.

use common::{
    db::{
        committedfile::CommittedFile,
        diff::find_name_collisions,
        file::{FileEntry, FileId},
        filepath::FilePath,
        manytomany::ancestry::Ancestry,
    },
    testing::{TestRepo, Tree},
};
use rstest::rstest;

fn pairs(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
    pairs.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect()
}

/// Commits `before` and then `after` on `main`, and finds the collisions `after` brings.
async fn collisions(before: &Tree, after: &Tree) -> Result<Vec<(String, String)>, anyhow::Error> {
    let mut repo = TestRepo::new().await?;
    let c1 = repo.commit(repo.main, before).await?;
    let c2 = repo.commit(repo.main, after).await?;
    let (root1, root2) = (repo.root_file_id(c1).await?, repo.root_file_id(c2).await?);
    find_name_collisions(&mut repo.db, Some(root1), Some(root2)).await
}

fn docs() -> Tree {
    Tree::new()
        .file("top.txt", "top")
        .file("docs/Readme.md", "readme")
        .file("docs/guide/intro.md", "intro")
}

mod refused {
    use super::*;

    #[tokio::test]
    async fn a_new_file_with_an_unchanged_siblings_name_in_another_case() -> Result<(), anyhow::Error> {
        let found = collisions(&docs(), &docs().file("docs/README.md", "other")).await?;

        assert_eq!(found, pairs(&[("docs/README.md", "docs/Readme.md")]));
        Ok(())
    }

    #[tokio::test]
    async fn two_new_files_with_one_name() -> Result<(), anyhow::Error> {
        let found = collisions(&docs(), &docs().file("Foo.txt", "1").file("foo.txt", "2")).await?;

        assert_eq!(found, pairs(&[("Foo.txt", "foo.txt")]));
        Ok(())
    }

    /// Every other name in the group is paired with the first.
    #[tokio::test]
    async fn three_names_in_one_group() -> Result<(), anyhow::Error> {
        let found = collisions(&docs(), &docs().file("Foo", "1").file("foo", "2").file("FOO", "3")).await?;

        assert_eq!(found, pairs(&[("FOO", "Foo"), ("FOO", "foo")]));
        Ok(())
    }

    #[tokio::test]
    async fn a_new_folder_with_an_unchanged_files_name() -> Result<(), anyhow::Error> {
        let found = collisions(&docs(), &docs().file("Top.txt/x.txt", "x")).await?;

        assert_eq!(found, pairs(&[("Top.txt", "top.txt")]));
        Ok(())
    }

    /// The new folder's contents are all new, so they're checked as the walk goes into it, at every depth.
    #[tokio::test]
    async fn names_inside_an_added_folder() -> Result<(), anyhow::Error> {
        let after = docs()
            .file("new/A.txt", "1").file("new/a.txt", "2")
            .file("new/sub/X", "3").dir("new/sub/x");

        let found = collisions(&docs(), &after).await?;

        assert_eq!(found, pairs(&[("new/A.txt", "new/a.txt"), ("new/sub/X", "new/sub/x")]));
        Ok(())
    }

    #[tokio::test]
    async fn names_inside_an_unchanged_folder_that_gained_one() -> Result<(), anyhow::Error> {
        let found = collisions(&docs(), &docs().file("docs/guide/INTRO.md", "other")).await?;

        assert_eq!(found, pairs(&[("docs/guide/INTRO.md", "docs/guide/intro.md")]));
        Ok(())
    }

    #[tokio::test]
    async fn names_inside_a_file_made_a_folder() -> Result<(), anyhow::Error> {
        let after = docs().without("top.txt").file("top.txt/B", "1").file("top.txt/b", "2");

        let found = collisions(&docs(), &after).await?;

        assert_eq!(found, pairs(&[("top.txt/B", "top.txt/b")]));
        Ok(())
    }

    /// `B.txt` renamed to `A.txt`: the trees alone show a delete and an add, and the add is a new name.
    #[tokio::test]
    async fn a_rename_onto_a_siblings_name_in_another_case() -> Result<(), anyhow::Error> {
        let before = Tree::new().file("a.txt", "a").file("B.txt", "b");
        let after = Tree::new().file("a.txt", "a").file("A.txt", "b");

        assert_eq!(collisions(&before, &after).await?, pairs(&[("A.txt", "a.txt")]));
        Ok(())
    }

    /// A renamed folder is new in its parent, so all of its contents are checked, and a collision it already held is
    /// found too.
    #[tokio::test]
    async fn names_a_renamed_folder_already_held() -> Result<(), anyhow::Error> {
        let before = Tree::new().file("Dir/A", "1").file("Dir/a", "2");
        let after = Tree::new().file("dir/A", "1").file("dir/a", "2");

        assert_eq!(collisions(&before, &after).await?, pairs(&[("dir/A", "dir/a")]));
        Ok(())
    }

    #[rstest]
    #[case::composed_and_decomposed("caf\u{E9}", "cafe\u{301}")]
    #[case::sharp_s("stra\u{DF}e", "STRASSE")]
    #[case::kelvin_sign("\u{212A}elvin", "kelvin")]
    #[case::non_ascii_case("\u{C4}pfel", "\u{E4}pfel")]
    #[tokio::test]
    async fn names_unicode_reads_as_one(#[case] unchanged: &str, #[case] added: &str) -> Result<(), anyhow::Error> {
        let before = docs().file(&format!("docs/{unchanged}"), "1");
        let after = before.clone().file(&format!("docs/{added}"), "2");

        let found = collisions(&before, &after).await?;

        let mut expected = [format!("docs/{unchanged}"), format!("docs/{added}")];
        expected.sort();
        assert_eq!(found, vec![(expected[0].clone(), expected[1].clone())]);
        Ok(())
    }

    #[tokio::test]
    async fn names_in_a_first_commit() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let c1 = repo.commit(repo.main, &Tree::new().file("x/Y", "1").file("x/y", "2")).await?;
        let root = repo.root_file_id(c1).await?;

        let found = find_name_collisions(&mut repo.db, None, Some(root)).await?;

        assert_eq!(found, pairs(&[("x/Y", "x/y")]));
        Ok(())
    }

    #[tokio::test]
    async fn collisions_in_several_folders_are_all_found() -> Result<(), anyhow::Error> {
        let after = docs().file("TOP.TXT", "1").file("docs/readme.md", "2").file("docs/guide/Intro.md", "3");

        let found = collisions(&docs(), &after).await?;

        assert_eq!(found, pairs(&[
            ("TOP.TXT", "top.txt"),
            ("docs/Readme.md", "docs/readme.md"),
            ("docs/guide/Intro.md", "docs/guide/intro.md"),
        ]));
        Ok(())
    }
}

mod allowed {
    use super::*;

    #[tokio::test]
    async fn the_same_tree() -> Result<(), anyhow::Error> {
        assert_eq!(collisions(&docs(), &docs()).await?, pairs(&[]));
        Ok(())
    }

    #[tokio::test]
    async fn the_same_root_on_both_sides() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let c1 = repo.commit(repo.main, &Tree::new().file("A", "1").file("a", "2")).await?;
        let root = repo.root_file_id(c1).await?;

        assert_eq!(find_name_collisions(&mut repo.db, Some(root), Some(root)).await?, pairs(&[]));
        Ok(())
    }

    #[tokio::test]
    async fn names_that_only_look_alike() -> Result<(), anyhow::Error> {
        let after = docs()
            .file("docs/Readme.txt", "1")
            .file("docs/Read me.md", "2")
            .file("docs/Readme.md.md", "3")
            .file("docs/\u{131}", "dotless i")
            .file("docs/i", "i")
            .file("docs/\u{C5}", "A with a ring")
            .file("docs/A", "A");

        assert_eq!(collisions(&docs(), &after).await?, pairs(&[]));
        Ok(())
    }

    /// The same name in two folders is two paths.
    #[tokio::test]
    async fn one_name_in_different_folders() -> Result<(), anyhow::Error> {
        let after = docs().file("README.md", "1").file("docs/guide/readme.md", "2");

        assert_eq!(collisions(&docs(), &after).await?, pairs(&[]));
        Ok(())
    }

    /// The old name is gone, so nothing in the new tree shares the new one.
    #[rstest]
    #[case::a_file("docs/Readme.md", "docs/README.md")]
    #[case::a_folder("docs/guide", "docs/Guide")]
    #[tokio::test]
    async fn a_rename_only_by_case(#[case] from: &str, #[case] to: &str) -> Result<(), anyhow::Error> {
        let mut after = Tree::new();
        for (path, entry) in docs().entries() {
            let path = match path.strip_prefix(from) {
                Some(rest) => format!("{to}{rest}"),
                None => path.clone(),
            };
            after = match entry {
                common::testing::TreeEntry::Dir => after.dir(&path),
                common::testing::TreeEntry::File(contents) => after.file(&path, contents),
            };
        }

        assert_eq!(collisions(&docs(), &after).await?, pairs(&[]));
        Ok(())
    }

    #[tokio::test]
    async fn a_changed_file() -> Result<(), anyhow::Error> {
        assert_eq!(collisions(&docs(), &docs().file("docs/Readme.md", "changed")).await?, pairs(&[]));
        Ok(())
    }

    /// A collision the parent already had isn't this commit's doing, in a folder that didn't change, one that gained
    /// an unrelated name, or one where a colliding file changed.
    #[rstest]
    #[case::in_an_unchanged_folder(|tree: Tree| tree.file("top.txt", "changed"))]
    #[case::beside_a_new_name(|tree: Tree| tree.file("deep/er/other.txt", "new"))]
    #[case::when_one_of_them_changes(|tree: Tree| tree.file("deep/er/A.txt", "changed"))]
    #[tokio::test]
    async fn a_collision_the_parent_had(#[case] change: fn(Tree) -> Tree) -> Result<(), anyhow::Error> {
        let before = docs().file("deep/er/A.txt", "1").file("deep/er/a.txt", "2");

        assert_eq!(collisions(&before, &change(before.clone())).await?, pairs(&[]));
        Ok(())
    }

    #[tokio::test]
    async fn a_deleted_name_coming_back_in_another_case() -> Result<(), anyhow::Error> {
        let after = docs().without("docs/Readme.md").file("docs/README.MD", "readme");

        assert_eq!(collisions(&docs(), &after).await?, pairs(&[]));
        Ok(())
    }
}

/// Two children of one folder with exactly the same path, which `Tree` can't hold, so the rows are written here. A
/// client never makes such a commit, but nothing else stops one: `find_changes` reads the folder as having one.
mod the_same_path {
    use super::*;

    /// Commits `before` and then `after`, then gives the second commit's root another child at `path`.
    async fn with_a_second(before: &Tree, after: &Tree, path: &str) -> Result<Vec<(String, String)>, anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let c1 = repo.commit(repo.main, before).await?;
        let c2 = repo.commit(repo.main, after).await?;
        let (root1, root2) = (repo.root_file_id(c1).await?, repo.root_file_id(c2).await?);

        let creation_time = jiff::Timestamp::now();
        let file_id = FileId::new(&creation_time);
        toasty::create!(Ancestry { creation_time, revision: 100, parent_file_id: root2, child_file_id: file_id }).exec(&mut repo.db).await?;
        toasty::create!(CommittedFile { file_id, creation_time, revision: 100, entry: toasty::Json(FileEntry::Directory) }).exec(&mut repo.db).await?;
        toasty::create!(FilePath { file_id, creation_time, revision: 100, path }).exec(&mut repo.db).await?;

        find_name_collisions(&mut repo.db, Some(root1), Some(root2)).await
    }

    #[tokio::test]
    async fn twice_new() -> Result<(), anyhow::Error> {
        let found = with_a_second(&docs(), &docs().file("new.txt", "1"), "new.txt").await?;

        assert_eq!(found, pairs(&[("new.txt", "new.txt")]));
        Ok(())
    }

    #[tokio::test]
    async fn as_an_unchanged_file() -> Result<(), anyhow::Error> {
        let found = with_a_second(&docs(), &docs().file("new.txt", "1"), "top.txt").await?;

        assert_eq!(found, pairs(&[("top.txt", "top.txt")]));
        Ok(())
    }

    /// Both are new rows at a path the folder already had.
    #[tokio::test]
    async fn as_a_changed_file() -> Result<(), anyhow::Error> {
        let found = with_a_second(&docs(), &docs().file("top.txt", "changed"), "top.txt").await?;

        assert_eq!(found, pairs(&[("top.txt", "top.txt")]));
        Ok(())
    }
}

/// Rows a new entry needs that are missing.
mod errors {
    use super::*;

    async fn missing_row(delete_path: bool) -> Result<String, anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let c1 = repo.commit(repo.main, &docs()).await?;
        let c2 = repo.commit(repo.main, &docs().file("docs/guide/new.md", "new")).await?;
        let (root1, root2) = (repo.root_file_id(c1).await?, repo.root_file_id(c2).await?);
        let file_id = repo.file_ids(c2).await?["docs/guide/new.md"];
        match delete_path {
            true => FilePath::filter_by_file_id(file_id).delete().exec(&mut repo.db).await?,
            false => CommittedFile::filter_by_file_id(file_id).delete().exec(&mut repo.db).await?,
        }

        let err = find_name_collisions(&mut repo.db, Some(root1), Some(root2)).await.expect_err("found collisions with a row missing");
        Ok(format!("{err:#}").replace(&format!("{file_id:?}"), "FILE_ID"))
    }

    #[tokio::test]
    async fn an_entry_with_no_path_is_an_error() -> Result<(), anyhow::Error> {
        assert_eq!(missing_row(true).await?, "Path with FILE_ID not found");
        Ok(())
    }

    #[tokio::test]
    async fn an_entry_with_no_committed_file_is_an_error() -> Result<(), anyhow::Error> {
        assert_eq!(missing_row(false).await?, "CommittedFile FILE_ID not found");
        Ok(())
    }

    /// An unchanged name is only read once the folder gained one.
    #[tokio::test]
    async fn an_unchanged_entry_with_no_path_is_an_error() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let c1 = repo.commit(repo.main, &docs()).await?;
        let c2 = repo.commit(repo.main, &docs().file("docs/guide/new.md", "new")).await?;
        let (root1, root2) = (repo.root_file_id(c1).await?, repo.root_file_id(c2).await?);
        let file_id = repo.file_ids(c2).await?["docs/guide/intro.md"];
        FilePath::filter_by_file_id(file_id).delete().exec(&mut repo.db).await?;

        let err = find_name_collisions(&mut repo.db, Some(root1), Some(root2)).await.expect_err("found collisions with a row missing");
        assert_eq!(format!("{err:#}").replace(&format!("{file_id:?}"), "FILE_ID"), "Path with FILE_ID not found");
        Ok(())
    }
}
