//! How the enums stored as table columns are saved: `Parent` (a workspace's `working_parent` and a branch's `parent`),
//! `PendingFileType`, `CommitChangeType` and `LockType`. Unlike the merge in progress, which `workspace.db` keeps as JSON
//! text, toasty saves these as columns of their own: a `TEXT` column holding the variant's name in snake case, which a
//! `CHECK` constraint limits to the names there were when the table was made, and a nullable column for each field of
//! each variant, named after the enum's column and the field. A database's tables are made once, when it's created, and
//! the client and server open existing ones as they are:
//!
//! - Renaming a variant or a field (or its `#[column(...)]` name) changes what's saved, and saved rows stop loading.
//! - Adding a variant or a field changes the table, and an existing database refuses to save it.
//! - Reordering variants changes nothing saved, since only names are stored. It does change the order of the names in a
//!   new table's `CHECK`, so the table's snapshot below fails, and can be accepted.
//!
//! The snapshots of each table pin its columns and the names its `CHECK` allows, and the round trips pin each variant's
//! columns, both as written and as a hand-written row loading. The `match`es on each enum here have no `_` arm, so a new
//! variant doesn't compile until it has cases of its own.

use common::{
    db::{
        branch::BranchId,
        commit::CommitId,
        commitchange::{CommitChange, CommitChangeType},
        file::FileId,
        lock::{Lock, LockType},
        onetomany::branchparents::{BranchParents, Parent},
    },
    open_workspace_db,
    testing::{TestRepo, TestWorkspace, Tree},
    workspace::{
        manytomany::pendingfile::{PendingFile, PendingFileType},
        workspace::{Workspace, WorkspaceId},
    },
};
use insta::assert_snapshot;
use rstest::rstest;
use toasty::stmt::Value;
use uuid::Uuid;

fn uuid(n: u128) -> Uuid {
    Uuid::from_u128(0x0193_0000_0000_7000_8000_0000_0000_0000 | n)
}

fn branch_id(n: u128) -> BranchId {
    BranchId(uuid(n))
}

fn file_id(n: u128) -> FileId {
    FileId(uuid(n))
}

/// How a UUID is saved: its 16 bytes, most significant first
fn uuid_bytes(n: u128) -> Value {
    Value::Bytes(uuid(n).as_bytes().to_vec())
}

/// The rows `sql` selects, each as its columns
async fn select(db: &mut toasty::Db, sql: &str) -> Result<Vec<Vec<Value>>, anyhow::Error> {
    toasty::sql::query(sql).exec(db).await?
        .into_iter()
        .map(|row| match row {
            Value::Record(record) => Ok(record.fields),
            other => anyhow::bail!("expected a record, got {other:?}"),
        })
        .collect()
}

/// The table's `CREATE TABLE` statement, one column or constraint to a line
async fn table_sql(db: &mut toasty::Db, table: &str) -> Result<String, anyhow::Error> {
    let rows = select(db, &format!("SELECT sql FROM sqlite_master WHERE type = 'table' AND name = '{table}'")).await?;
    let [row] = rows.as_slice() else { anyhow::bail!("expected one table named {table}, found {}", rows.len()) };
    let [Value::String(sql)] = row.as_slice() else { anyhow::bail!("expected the SQL text, got {row:?}") };

    // Splits at the commas between the columns, not the ones inside a column's parentheses
    let (start, columns) = sql.split_once('(').ok_or_else(|| anyhow::anyhow!("no columns in {sql}"))?;
    let columns = columns.strip_suffix(')').ok_or_else(|| anyhow::anyhow!("no closing parenthesis in {sql}"))?;
    let mut lines = vec![format!("{start}(")];
    let (mut depth, mut column) = (0, String::new());
    for c in columns.chars() {
        match c {
            '(' => depth += 1,
            ')' => depth -= 1,
            ',' if depth == 0 => {
                lines.push(format!("    {},", column.trim()));
                column.clear();
                continue;
            }
            _ => {}
        }
        column.push(c);
    }
    lines.push(format!("    {}", column.trim()));
    lines.push(")".to_string());
    Ok(lines.join("\n"))
}

mod tables {
    use super::*;

    #[tokio::test]
    async fn workspaces() -> Result<(), anyhow::Error> {
        let ws = TestWorkspace::new().await?;
        assert_snapshot!(table_sql(&mut open_workspace_db(&ws.dir).await?, "workspaces").await?, @r#"
        CREATE TABLE "workspaces" (
            "workspace_id" BLOB NOT NULL,
            "name" TEXT NOT NULL,
            "user_id" BLOB NOT NULL,
            "server_url_server_url" TEXT NOT NULL,
            "working_parent" TEXT NOT NULL CHECK ("working_parent" IN ('branch', 'commit')),
            "working_parent_branch_id" BLOB,
            "working_parent_commit_id" INTEGER,
            "files_matched_at" TEXT NOT NULL,
            "active_merge" TEXT NOT NULL,
            PRIMARY KEY ("workspace_id")
        )
        "#);
        Ok(())
    }

    #[tokio::test]
    async fn pending_files() -> Result<(), anyhow::Error> {
        let ws = TestWorkspace::new().await?;
        assert_snapshot!(table_sql(&mut open_workspace_db(&ws.dir).await?, "pending_files").await?, @r#"
        CREATE TABLE "pending_files" (
            "path" TEXT NOT NULL,
            "pending_file_type" TEXT NOT NULL CHECK ("pending_file_type" IN ('add', 'changed', 'renamed', 'renamed_and_changed', 'delete')),
            "pending_file_type_changed_file_id" BLOB,
            "pending_file_type_renamed_file_id" BLOB,
            "pending_file_type_renamed_and_changed_file_id" BLOB,
            "pending_file_type_delete_file_id" BLOB,
            "is_dir" BOOLEAN NOT NULL,
            "to_be_committed" BOOLEAN NOT NULL,
            "workspace_id" BLOB NOT NULL,
            PRIMARY KEY ("path")
        )
        "#);
        Ok(())
    }

    #[tokio::test]
    async fn branch_parents() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        assert_snapshot!(table_sql(&mut repo.db, "branch_parents").await?, @r#"
        CREATE TABLE "branch_parents" (
            "branch_id" BLOB NOT NULL,
            "creation_time" TEXT NOT NULL,
            "revision" INTEGER NOT NULL,
            "parent" TEXT NOT NULL CHECK ("parent" IN ('branch', 'commit')),
            "parent_branch_id" BLOB,
            "parent_commit_id" INTEGER,
            PRIMARY KEY ("branch_id")
        )
        "#);
        Ok(())
    }

    #[tokio::test]
    async fn commit_changes() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        assert_snapshot!(table_sql(&mut repo.db, "commit_changes").await?, @r#"
        CREATE TABLE "commit_changes" (
            "commit_id" INTEGER NOT NULL,
            "path" TEXT NOT NULL,
            "change_type" TEXT NOT NULL CHECK ("change_type" IN ('added', 'changed', 'deleted', 'renamed', 'renamed_and_changed')),
            "change_type_renamed_from" TEXT,
            "change_type_renamed_and_changed_from" TEXT,
            "is_dir" BOOLEAN NOT NULL,
            "revision" INTEGER NOT NULL,
            PRIMARY KEY ("commit_id", "path")
        )
        "#);
        Ok(())
    }

    #[tokio::test]
    async fn locks() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        assert_snapshot!(table_sql(&mut repo.db, "locks").await?, @r#"
        CREATE TABLE "locks" (
            "lock_id" BLOB NOT NULL,
            "file_path" TEXT NOT NULL,
            "destination_branch_id" BLOB NOT NULL,
            "holder_branch_id" BLOB NOT NULL,
            "holder_commit_id" INTEGER,
            "lock_type" TEXT NOT NULL CHECK ("lock_type" IN ('locked', 'retained')),
            "user_id" BLOB NOT NULL,
            "workspace_name" TEXT NOT NULL,
            "creation_time" TEXT NOT NULL,
            "revision" INTEGER NOT NULL,
            PRIMARY KEY ("lock_id")
        )
        "#);
        Ok(())
    }
}

/// The enum's columns in the only row of `table`
async fn saved(db: &mut toasty::Db, table: &str, columns: &[&str]) -> Result<Vec<Value>, anyhow::Error> {
    let mut rows = select(db, &format!("SELECT {} FROM {table}", columns.join(", "))).await?;
    anyhow::ensure!(rows.len() == 1, "expected one row in {table}, found {}", rows.len());
    Ok(rows.remove(0))
}

/// Sets the enum's columns in every row of `table` (the tests have one) with SQL rather than through the model
async fn hand_write(db: &mut toasty::Db, table: &str, columns: &[&str], values: Vec<Value>) -> Result<(), anyhow::Error> {
    anyhow::ensure!(columns.len() == values.len(), "{} columns but {} values", columns.len(), values.len());
    // A null is written as `NULL`, since toasty can't bind one without its type
    let (mut assignments, mut bound) = (Vec::new(), Vec::new());
    for (column, value) in columns.iter().zip(values) {
        if value == Value::Null {
            assignments.push(format!("{column} = NULL"));
        } else {
            bound.push(value);
            assignments.push(format!("{column} = ?{}", bound.len()));
        }
    }
    let mut statement = toasty::sql::statement(format!("UPDATE {table} SET {}", assignments.join(", ")));
    for value in bound {
        statement = statement.bind(value);
    }
    anyhow::ensure!(statement.exec(db).await? == 1, "expected to update one row in {table}");
    Ok(())
}

fn text(s: &str) -> Value {
    Value::String(s.to_string())
}

mod parent {
    use super::*;

    const WORKSPACE_COLUMNS: [&str; 3] = ["working_parent", "working_parent_branch_id", "working_parent_commit_id"];
    const BRANCH_COLUMNS: [&str; 3] = ["parent", "parent_branch_id", "parent_commit_id"];

    fn another(parent: &Parent) -> Parent {
        match parent {
            Parent::Branch(_) => Parent::Commit(CommitId(99)),
            Parent::Commit(_) => Parent::Branch(branch_id(99)),
        }
    }

    #[rstest]
    #[case::branch(Parent::Branch(branch_id(1)), vec![text("branch"), uuid_bytes(1), Value::Null])]
    #[case::commit(Parent::Commit(CommitId(7)), vec![text("commit"), Value::Null, Value::I64(7)])]
    #[tokio::test]
    async fn a_workspace_saves_its_parent_like_this(#[case] parent: Parent, #[case] columns: Vec<Value>) -> Result<(), anyhow::Error> {
        let ws = TestWorkspace::new().await?;
        let mut workspace_db = open_workspace_db(&ws.dir).await?;
        Workspace::update_by_workspace_id(WorkspaceId::default()).working_parent(parent).exec(&mut workspace_db).await?;

        assert_eq!(saved(&mut workspace_db, "workspaces", &WORKSPACE_COLUMNS).await?, columns);
        Ok(())
    }

    #[rstest]
    #[case::branch(Parent::Branch(branch_id(1)), vec![text("branch"), uuid_bytes(1), Value::Null])]
    #[case::commit(Parent::Commit(CommitId(7)), vec![text("commit"), Value::Null, Value::I64(7)])]
    #[tokio::test]
    async fn a_workspace_loads_its_parent_from_these_columns(#[case] parent: Parent, #[case] columns: Vec<Value>) -> Result<(), anyhow::Error> {
        let ws = TestWorkspace::new().await?;
        let mut workspace_db = open_workspace_db(&ws.dir).await?;
        Workspace::update_by_workspace_id(WorkspaceId::default()).working_parent(another(&parent)).exec(&mut workspace_db).await?;
        hand_write(&mut workspace_db, "workspaces", &WORKSPACE_COLUMNS, columns).await?;

        assert_eq!(ws.workspace().await?.working_parent, parent);
        Ok(())
    }

    #[rstest]
    #[case::branch(Parent::Branch(branch_id(1)), vec![text("branch"), uuid_bytes(1), Value::Null])]
    #[case::commit(Parent::Commit(CommitId(7)), vec![text("commit"), Value::Null, Value::I64(7)])]
    #[tokio::test]
    async fn a_branch_saves_its_parent_like_this(#[case] parent: Parent, #[case] columns: Vec<Value>) -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        repo.branch("feature", parent).await?;

        assert_eq!(saved(&mut repo.db, "branch_parents", &BRANCH_COLUMNS).await?, columns);
        Ok(())
    }

    #[rstest]
    #[case::branch(Parent::Branch(branch_id(1)), vec![text("branch"), uuid_bytes(1), Value::Null])]
    #[case::commit(Parent::Commit(CommitId(7)), vec![text("commit"), Value::Null, Value::I64(7)])]
    #[tokio::test]
    async fn a_branch_loads_its_parent_from_these_columns(#[case] parent: Parent, #[case] columns: Vec<Value>) -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let branch = repo.branch("feature", another(&parent)).await?;
        hand_write(&mut repo.db, "branch_parents", &BRANCH_COLUMNS, columns).await?;

        let branch_parents = BranchParents::filter_by_branch_id(branch).first().exec(&mut repo.db).await?;
        assert_eq!(branch_parents.map(|row| row.parent), Some(parent));
        Ok(())
    }
}

mod pending_file_type {
    use super::*;

    const COLUMNS: [&str; 5] = [
        "pending_file_type",
        "pending_file_type_changed_file_id",
        "pending_file_type_renamed_file_id",
        "pending_file_type_renamed_and_changed_file_id",
        "pending_file_type_delete_file_id",
    ];

    async fn add_pending_file(ws: &TestWorkspace, pending_file_type: PendingFileType) -> Result<(), anyhow::Error> {
        toasty::create!(PendingFile {
            path: "a.txt",
            pending_file_type,
            is_dir: false,
            to_be_committed: true,
            workspace_id: WorkspaceId::default(),
        }).exec(&mut open_workspace_db(&ws.dir).await?).await?;
        Ok(())
    }

    #[rstest]
    #[case::add(PendingFileType::Add, vec![text("add"), Value::Null, Value::Null, Value::Null, Value::Null])]
    #[case::changed(PendingFileType::Changed { changed_file_id: file_id(1) }, vec![text("changed"), uuid_bytes(1), Value::Null, Value::Null, Value::Null])]
    #[case::renamed(PendingFileType::Renamed { renamed_file_id: file_id(2) }, vec![text("renamed"), Value::Null, uuid_bytes(2), Value::Null, Value::Null])]
    #[case::renamed_and_changed(PendingFileType::RenamedAndChanged { renamed_and_changed_file_id: file_id(3) }, vec![text("renamed_and_changed"), Value::Null, Value::Null, uuid_bytes(3), Value::Null])]
    #[case::delete(PendingFileType::Delete { delete_file_id: file_id(4) }, vec![text("delete"), Value::Null, Value::Null, Value::Null, uuid_bytes(4)])]
    #[tokio::test]
    async fn is_saved_like_this(#[case] pending_file_type: PendingFileType, #[case] columns: Vec<Value>) -> Result<(), anyhow::Error> {
        let ws = TestWorkspace::new().await?;
        add_pending_file(&ws, pending_file_type).await?;

        assert_eq!(saved(&mut open_workspace_db(&ws.dir).await?, "pending_files", &COLUMNS).await?, columns);
        Ok(())
    }

    #[rstest]
    #[case::add(PendingFileType::Add, vec![text("add"), Value::Null, Value::Null, Value::Null, Value::Null])]
    #[case::changed(PendingFileType::Changed { changed_file_id: file_id(1) }, vec![text("changed"), uuid_bytes(1), Value::Null, Value::Null, Value::Null])]
    #[case::renamed(PendingFileType::Renamed { renamed_file_id: file_id(2) }, vec![text("renamed"), Value::Null, uuid_bytes(2), Value::Null, Value::Null])]
    #[case::renamed_and_changed(PendingFileType::RenamedAndChanged { renamed_and_changed_file_id: file_id(3) }, vec![text("renamed_and_changed"), Value::Null, Value::Null, uuid_bytes(3), Value::Null])]
    #[case::delete(PendingFileType::Delete { delete_file_id: file_id(4) }, vec![text("delete"), Value::Null, Value::Null, Value::Null, uuid_bytes(4)])]
    #[tokio::test]
    async fn loads_from_these_columns(#[case] pending_file_type: PendingFileType, #[case] columns: Vec<Value>) -> Result<(), anyhow::Error> {
        let ws = TestWorkspace::new().await?;
        let another = match pending_file_type {
            PendingFileType::Delete { .. } => PendingFileType::Add,
            PendingFileType::Add | PendingFileType::Changed { .. } | PendingFileType::Renamed { .. } | PendingFileType::RenamedAndChanged { .. } => {
                PendingFileType::Delete { delete_file_id: file_id(99) }
            }
        };
        add_pending_file(&ws, another).await?;
        hand_write(&mut open_workspace_db(&ws.dir).await?, "pending_files", &COLUMNS, columns).await?;

        let pending_files = ws.pending_files().await?;
        assert_eq!(pending_files.iter().map(|row| &row.pending_file_type).collect::<Vec<_>>(), [&pending_file_type]);
        Ok(())
    }
}

mod commit_change_type {
    use super::*;

    const COLUMNS: [&str; 3] = ["change_type", "change_type_renamed_from", "change_type_renamed_and_changed_from"];

    async fn add_commit_change(repo: &mut TestRepo, change_type: CommitChangeType) -> Result<(), anyhow::Error> {
        toasty::create!(CommitChange {
            commit_id: CommitId(1),
            path: "a.txt",
            change_type,
            is_dir: false,
            revision: 2,
        }).exec(&mut repo.db).await?;
        Ok(())
    }

    #[rstest]
    #[case::added(CommitChangeType::Added, vec![text("added"), Value::Null, Value::Null])]
    #[case::changed(CommitChangeType::Changed, vec![text("changed"), Value::Null, Value::Null])]
    #[case::deleted(CommitChangeType::Deleted, vec![text("deleted"), Value::Null, Value::Null])]
    #[case::renamed(CommitChangeType::Renamed { renamed_from: "old/a.txt".to_string() }, vec![text("renamed"), text("old/a.txt"), Value::Null])]
    #[case::renamed_and_changed(CommitChangeType::RenamedAndChanged { renamed_and_changed_from: "old/a.txt".to_string() }, vec![text("renamed_and_changed"), Value::Null, text("old/a.txt")])]
    #[tokio::test]
    async fn is_saved_like_this(#[case] change_type: CommitChangeType, #[case] columns: Vec<Value>) -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        add_commit_change(&mut repo, change_type).await?;

        assert_eq!(saved(&mut repo.db, "commit_changes", &COLUMNS).await?, columns);
        Ok(())
    }

    #[rstest]
    #[case::added(CommitChangeType::Added, vec![text("added"), Value::Null, Value::Null])]
    #[case::changed(CommitChangeType::Changed, vec![text("changed"), Value::Null, Value::Null])]
    #[case::deleted(CommitChangeType::Deleted, vec![text("deleted"), Value::Null, Value::Null])]
    #[case::renamed(CommitChangeType::Renamed { renamed_from: "old/a.txt".to_string() }, vec![text("renamed"), text("old/a.txt"), Value::Null])]
    #[case::renamed_and_changed(CommitChangeType::RenamedAndChanged { renamed_and_changed_from: "old/a.txt".to_string() }, vec![text("renamed_and_changed"), Value::Null, text("old/a.txt")])]
    #[tokio::test]
    async fn loads_from_these_columns(#[case] change_type: CommitChangeType, #[case] columns: Vec<Value>) -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let another = match change_type {
            CommitChangeType::Renamed { .. } => CommitChangeType::Added,
            CommitChangeType::Added | CommitChangeType::Changed | CommitChangeType::Deleted | CommitChangeType::RenamedAndChanged { .. } => {
                CommitChangeType::Renamed { renamed_from: "elsewhere.txt".to_string() }
            }
        };
        add_commit_change(&mut repo, another).await?;
        hand_write(&mut repo.db, "commit_changes", &COLUMNS, columns).await?;

        let commit_changes = CommitChange::filter_by_commit_id(CommitId(1)).exec(&mut repo.db).await?;
        assert_eq!(commit_changes.iter().map(|row| &row.change_type).collect::<Vec<_>>(), [&change_type]);
        Ok(())
    }
}

mod lock_type {
    use super::*;

    async fn add_lock(repo: &mut TestRepo, lock_type: LockType) -> Result<(), anyhow::Error> {
        match lock_type {
            LockType::Locked => { repo.lock("a.txt", repo.main, repo.main).await?; }
            LockType::Retained => {
                let commit_id = repo.commit(repo.main, &Tree::new().file("a.txt", "a")).await?;
                repo.retained_lock("a.txt", repo.main, commit_id).await?;
            }
        }
        Ok(())
    }

    #[rstest]
    #[case::locked(LockType::Locked, "locked")]
    #[case::retained(LockType::Retained, "retained")]
    #[tokio::test]
    async fn is_saved_like_this(#[case] lock_type: LockType, #[case] column: &str) -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        add_lock(&mut repo, lock_type).await?;

        assert_eq!(saved(&mut repo.db, "locks", &["lock_type"]).await?, [text(column)]);
        Ok(())
    }

    #[rstest]
    #[case::locked(LockType::Locked, "locked")]
    #[case::retained(LockType::Retained, "retained")]
    #[tokio::test]
    async fn loads_from_this_column(#[case] lock_type: LockType, #[case] column: &str) -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        add_lock(&mut repo, match lock_type { LockType::Locked => LockType::Retained, LockType::Retained => LockType::Locked }).await?;
        hand_write(&mut repo.db, "locks", &["lock_type"], vec![text(column)]).await?;

        let locks = Lock::all().exec(&mut repo.db).await?;
        assert_eq!(locks.iter().map(|row| &row.lock_type).collect::<Vec<_>>(), [&lock_type]);
        Ok(())
    }
}

/// Rows that this version's toasty never writes, as a newer version, or a person editing the database, could leave
mod unexpected_rows {
    use super::*;

    /// A workspace whose repository has a branch with a parent, a lock and a commit change, and which has a pending file,
    /// so every table with one of the enums has a row. The workspace table is in `workspace.db` and the rest in the
    /// repository's database.
    async fn one_row_in_each_table() -> Result<TestWorkspace, anyhow::Error> {
        let mut ws = TestWorkspace::new().await?;
        let main = ws.repo.main;
        ws.repo.branch("feature", Parent::Branch(main)).await?;
        ws.repo.lock("a.txt", main, main).await?;
        toasty::create!(CommitChange {
            commit_id: CommitId(1),
            path: "a.txt",
            change_type: CommitChangeType::Added,
            is_dir: false,
            revision: 2,
        }).exec(&mut ws.repo.db).await?;
        toasty::create!(PendingFile {
            path: "a.txt",
            pending_file_type: PendingFileType::Add,
            is_dir: false,
            to_be_committed: true,
            workspace_id: WorkspaceId::default(),
        }).exec(&mut open_workspace_db(&ws.dir).await?).await?;
        Ok(ws)
    }

    async fn db_with(ws: &TestWorkspace, table: &str) -> Result<toasty::Db, anyhow::Error> {
        Ok(match table {
            "workspaces" | "pending_files" => open_workspace_db(&ws.dir).await?,
            _ => ws.repo.db.clone(),
        })
    }

    /// Adding a variant needs the existing databases' tables made again, since their `CHECK` only allows the names there
    /// were when they were made, and the names are matched exactly
    #[rstest]
    #[case::parent_of_a_workspace("workspaces", "working_parent", "tag")]
    #[case::parent_of_a_branch("branch_parents", "parent", "tag")]
    #[case::pending_file_type("pending_files", "pending_file_type", "copied")]
    #[case::commit_change_type("commit_changes", "change_type", "copied")]
    #[case::lock_type("locks", "lock_type", "shared")]
    #[case::the_variant_name_as_written_in_rust("workspaces", "working_parent", "Branch")]
    #[case::the_name_in_another_case("pending_files", "pending_file_type", "ADD")]
    #[case::empty("locks", "lock_type", "")]
    #[tokio::test]
    async fn an_existing_database_refuses_a_variant_it_does_not_know(#[case] table: &str, #[case] column: &str, #[case] name: &str) -> Result<(), anyhow::Error> {
        let ws = one_row_in_each_table().await?;
        let mut db = db_with(&ws, table).await?;

        let result = hand_write(&mut db, table, &[column], vec![text(name)]).await;
        let error = result.expect_err("the database saved a variant name it doesn't know").to_string();
        assert!(error.contains("CHECK constraint failed"), "{error}");
        Ok(())
    }

    #[rstest]
    #[case::parent_of_a_workspace("workspaces", &["working_parent", "working_parent_branch_id", "working_parent_commit_id"], vec![text("commit"), uuid_bytes(1), Value::Null])]
    #[case::parent_of_a_branch("branch_parents", &["parent", "parent_branch_id", "parent_commit_id"], vec![text("branch"), Value::Null, Value::I64(7)])]
    #[case::pending_file_type("pending_files", &["pending_file_type", "pending_file_type_changed_file_id", "pending_file_type_delete_file_id"], vec![text("changed"), Value::Null, uuid_bytes(1)])]
    #[case::commit_change_type("commit_changes", &["change_type", "change_type_renamed_from", "change_type_renamed_and_changed_from"], vec![text("renamed"), Value::Null, text("old.txt")])]
    #[tokio::test]
    async fn a_row_without_its_variants_field_does_not_load(#[case] table: &str, #[case] columns: &[&str], #[case] values: Vec<Value>) -> Result<(), anyhow::Error> {
        let ws = one_row_in_each_table().await?;
        let mut db = db_with(&ws, table).await?;
        hand_write(&mut db, table, columns, values).await?;

        let loaded = match table {
            "workspaces" => Workspace::all().exec(&mut db).await.map(|rows| format!("{:?}", rows[0].working_parent)),
            "branch_parents" => BranchParents::all().exec(&mut db).await.map(|rows| format!("{:?}", rows[0].parent)),
            "pending_files" => PendingFile::all().exec(&mut db).await.map(|rows| format!("{:?}", rows[0].pending_file_type)),
            "commit_changes" => CommitChange::all().exec(&mut db).await.map(|rows| format!("{:?}", rows[0].change_type)),
            _ => unreachable!("no enum with fields in {table}"),
        };
        assert!(loaded.is_err(), "loaded as {loaded:?}");
        Ok(())
    }

    /// Only the variant's own columns are read. Saving another variant through the model empties the old variant's
    /// columns anyway (see the tests that a workspace saves a commit parent and a branch saves its parent).
    #[tokio::test]
    async fn a_value_in_another_variants_column_is_ignored() -> Result<(), anyhow::Error> {
        let ws = one_row_in_each_table().await?;
        let mut workspace_db = open_workspace_db(&ws.dir).await?;
        let mut repo_db = ws.repo.db.clone();
        hand_write(&mut workspace_db, "workspaces", &["working_parent", "working_parent_branch_id", "working_parent_commit_id"], vec![text("branch"), uuid_bytes(1), Value::I64(7)]).await?;
        hand_write(&mut workspace_db, "pending_files", &["pending_file_type", "pending_file_type_delete_file_id"], vec![text("add"), uuid_bytes(2)]).await?;
        hand_write(&mut repo_db, "commit_changes", &["change_type", "change_type_renamed_from"], vec![text("changed"), text("old.txt")]).await?;

        assert_eq!(ws.workspace().await?.working_parent, Parent::Branch(branch_id(1)));
        assert_eq!(ws.pending_files().await?[0].pending_file_type, PendingFileType::Add);
        assert_eq!(CommitChange::all().exec(&mut repo_db).await?[0].change_type, CommitChangeType::Changed);
        Ok(())
    }
}
