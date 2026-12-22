CREATE TABLE IF NOT EXISTS "deleted_commits" (
    "commit_id" INTEGER NOT NULL,
    "time" TEXT NOT NULL,
    "revision" INTEGER NOT NULL,
    PRIMARY KEY ("commit_id")
);
-- #[toasty::breakpoint]
CREATE INDEX IF NOT EXISTS "index_deleted_commits_by_time" ON "deleted_commits" ("time");
-- #[toasty::breakpoint]
CREATE INDEX IF NOT EXISTS "index_deleted_commits_by_revision" ON "deleted_commits" ("revision");
-- #[toasty::breakpoint]
CREATE TABLE IF NOT EXISTS "deleted_locks" (
    "lock_id" BLOB NOT NULL,
    "time" TEXT NOT NULL,
    "revision" INTEGER NOT NULL,
    PRIMARY KEY ("lock_id")
);
-- #[toasty::breakpoint]
CREATE INDEX IF NOT EXISTS "index_deleted_locks_by_time" ON "deleted_locks" ("time");
-- #[toasty::breakpoint]
CREATE INDEX IF NOT EXISTS "index_deleted_locks_by_revision" ON "deleted_locks" ("revision");
-- #[toasty::breakpoint]
CREATE TABLE IF NOT EXISTS "branches" (
    "branch_id" BLOB NOT NULL,
    "name" TEXT NOT NULL,
    "creation_time" TEXT NOT NULL,
    "user_id" BLOB NOT NULL,
    "revision" INTEGER NOT NULL,
    PRIMARY KEY ("branch_id")
);
-- #[toasty::breakpoint]
CREATE INDEX IF NOT EXISTS "index_branches_by_name" ON "branches" ("name");
-- #[toasty::breakpoint]
CREATE INDEX IF NOT EXISTS "index_branches_by_creation_time" ON "branches" ("creation_time");
-- #[toasty::breakpoint]
CREATE INDEX IF NOT EXISTS "index_branches_by_user_id" ON "branches" ("user_id");
-- #[toasty::breakpoint]
CREATE INDEX IF NOT EXISTS "index_branches_by_revision" ON "branches" ("revision");
-- #[toasty::breakpoint]
CREATE TABLE IF NOT EXISTS "branch_commits" (
    "branch_id" BLOB NOT NULL,
    "commit_id" INTEGER NOT NULL,
    "creation_time" TEXT NOT NULL,
    "revision" INTEGER NOT NULL,
    PRIMARY KEY ("branch_id", "commit_id")
);
-- #[toasty::breakpoint]
CREATE INDEX IF NOT EXISTS "index_branch_commits_by_branch_id" ON "branch_commits" ("branch_id");
-- #[toasty::breakpoint]
CREATE UNIQUE INDEX IF NOT EXISTS "index_branch_commits_by_commit_id" ON "branch_commits" ("commit_id");
-- #[toasty::breakpoint]
CREATE INDEX IF NOT EXISTS "index_branch_commits_by_creation_time" ON "branch_commits" ("creation_time");
-- #[toasty::breakpoint]
CREATE INDEX IF NOT EXISTS "index_branch_commits_by_revision" ON "branch_commits" ("revision");
-- #[toasty::breakpoint]
CREATE TABLE IF NOT EXISTS "commit_changes" (
    "commit_id" INTEGER NOT NULL,
    "path" TEXT NOT NULL,
    "change_type" TEXT NOT NULL CHECK ("change_type" IN ('added', 'changed', 'deleted', 'renamed', 'renamed_and_changed')),
    "change_type_renamed_from" TEXT,
    "change_type_renamed_and_changed_from" TEXT,
    "is_dir" BOOLEAN NOT NULL,
    "revision" INTEGER NOT NULL,
    PRIMARY KEY ("commit_id", "path")
);
-- #[toasty::breakpoint]
CREATE INDEX IF NOT EXISTS "index_commit_changes_by_path" ON "commit_changes" ("path");
-- #[toasty::breakpoint]
CREATE INDEX IF NOT EXISTS "index_commit_changes_by_revision" ON "commit_changes" ("revision");
-- #[toasty::breakpoint]
CREATE TABLE IF NOT EXISTS "deleted_branches" (
    "branch_id" BLOB NOT NULL,
    "time" TEXT NOT NULL,
    "revision" INTEGER NOT NULL,
    PRIMARY KEY ("branch_id")
);
-- #[toasty::breakpoint]
CREATE INDEX IF NOT EXISTS "index_deleted_branches_by_time" ON "deleted_branches" ("time");
-- #[toasty::breakpoint]
CREATE INDEX IF NOT EXISTS "index_deleted_branches_by_revision" ON "deleted_branches" ("revision");
-- #[toasty::breakpoint]
CREATE TABLE IF NOT EXISTS "commits" (
    "commit_id" INTEGER NOT NULL,
    "root_file_id" BLOB NOT NULL,
    "message" TEXT NOT NULL,
    "creation_time" TEXT NOT NULL,
    "user_id" BLOB NOT NULL,
    "parent_commit_id" INTEGER,
    "merge_from_commit_id" INTEGER,
    "revision" INTEGER NOT NULL,
    PRIMARY KEY ("commit_id")
);
-- #[toasty::breakpoint]
CREATE INDEX IF NOT EXISTS "index_commits_by_root_file_id" ON "commits" ("root_file_id");
-- #[toasty::breakpoint]
CREATE INDEX IF NOT EXISTS "index_commits_by_creation_time" ON "commits" ("creation_time");
-- #[toasty::breakpoint]
CREATE INDEX IF NOT EXISTS "index_commits_by_user_id" ON "commits" ("user_id");
-- #[toasty::breakpoint]
CREATE INDEX IF NOT EXISTS "index_commits_by_parent_commit_id" ON "commits" ("parent_commit_id");
-- #[toasty::breakpoint]
CREATE INDEX IF NOT EXISTS "index_commits_by_merge_from_commit_id" ON "commits" ("merge_from_commit_id");
-- #[toasty::breakpoint]
CREATE INDEX IF NOT EXISTS "index_commits_by_revision" ON "commits" ("revision");
-- #[toasty::breakpoint]
CREATE TABLE IF NOT EXISTS "branch_parents" (
    "branch_id" BLOB NOT NULL,
    "creation_time" TEXT NOT NULL,
    "revision" INTEGER NOT NULL,
    "parent" TEXT NOT NULL CHECK ("parent" IN ('branch', 'commit')),
    "parent_branch_id" BLOB,
    "parent_commit_id" INTEGER,
    PRIMARY KEY ("branch_id")
);
-- #[toasty::breakpoint]
CREATE INDEX IF NOT EXISTS "index_branch_parents_by_creation_time" ON "branch_parents" ("creation_time");
-- #[toasty::breakpoint]
CREATE INDEX IF NOT EXISTS "index_branch_parents_by_revision" ON "branch_parents" ("revision");
-- #[toasty::breakpoint]
CREATE TABLE IF NOT EXISTS "locks" (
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
);
-- #[toasty::breakpoint]
CREATE INDEX IF NOT EXISTS "index_locks_by_file_path" ON "locks" ("file_path");
-- #[toasty::breakpoint]
CREATE INDEX IF NOT EXISTS "index_locks_by_destination_branch_id" ON "locks" ("destination_branch_id");
-- #[toasty::breakpoint]
CREATE INDEX IF NOT EXISTS "index_locks_by_holder_branch_id" ON "locks" ("holder_branch_id");
-- #[toasty::breakpoint]
CREATE INDEX IF NOT EXISTS "index_locks_by_holder_commit_id" ON "locks" ("holder_commit_id");
-- #[toasty::breakpoint]
CREATE INDEX IF NOT EXISTS "index_locks_by_user_id" ON "locks" ("user_id");
-- #[toasty::breakpoint]
CREATE INDEX IF NOT EXISTS "index_locks_by_revision" ON "locks" ("revision");
-- #[toasty::breakpoint]
CREATE TABLE IF NOT EXISTS "lock_rules" (
    "lock_rule_id" BLOB NOT NULL,
    "excluded_branches" TEXT NOT NULL,
    "pattern" TEXT NOT NULL,
    PRIMARY KEY ("lock_rule_id")
);
-- #[toasty::breakpoint]
CREATE TABLE IF NOT EXISTS "lock_rule_destinations" (
    "lock_rule_id" BLOB NOT NULL,
    "branch_id" BLOB NOT NULL,
    PRIMARY KEY ("lock_rule_id", "branch_id")
);
-- #[toasty::breakpoint]
CREATE INDEX IF NOT EXISTS "index_lock_rule_destinations_by_lock_rule_id" ON "lock_rule_destinations" ("lock_rule_id");
-- #[toasty::breakpoint]
CREATE INDEX IF NOT EXISTS "index_lock_rule_destinations_by_branch_id" ON "lock_rule_destinations" ("branch_id");
-- #[toasty::breakpoint]
CREATE TABLE IF NOT EXISTS "repositories" (
    "repository_id" BLOB NOT NULL,
    "name" TEXT NOT NULL,
    "commit_count" INTEGER NOT NULL,
    "blob_size_min" INTEGER NOT NULL,
    "blob_size_average" INTEGER NOT NULL,
    "blob_size_max" INTEGER NOT NULL,
    "revision" INTEGER NOT NULL,
    "pruned_revision" INTEGER NOT NULL,
    PRIMARY KEY ("repository_id")
);
-- #[toasty::breakpoint]
CREATE TABLE IF NOT EXISTS "ancestries" (
    "creation_time" TEXT NOT NULL,
    "revision" INTEGER NOT NULL,
    "parent_file_id" BLOB NOT NULL,
    "child_file_id" BLOB NOT NULL,
    PRIMARY KEY ("parent_file_id", "child_file_id")
);
-- #[toasty::breakpoint]
CREATE INDEX IF NOT EXISTS "index_ancestries_by_creation_time" ON "ancestries" ("creation_time");
-- #[toasty::breakpoint]
CREATE INDEX IF NOT EXISTS "index_ancestries_by_revision" ON "ancestries" ("revision");
-- #[toasty::breakpoint]
CREATE TABLE IF NOT EXISTS "committed_files" (
    "file_id" BLOB NOT NULL,
    "creation_time" TEXT NOT NULL,
    "revision" INTEGER NOT NULL,
    "path" TEXT NOT NULL,
    "entry" TEXT NOT NULL,
    PRIMARY KEY ("file_id")
);
-- #[toasty::breakpoint]
CREATE INDEX IF NOT EXISTS "index_committed_files_by_creation_time" ON "committed_files" ("creation_time");
-- #[toasty::breakpoint]
CREATE INDEX IF NOT EXISTS "index_committed_files_by_revision" ON "committed_files" ("revision");
