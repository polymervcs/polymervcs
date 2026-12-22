CREATE TABLE IF NOT EXISTS "workspaces" (
    "workspace_id" BLOB NOT NULL,
    "name" TEXT NOT NULL,
    "user_id" BLOB NOT NULL,
    "server_url" TEXT NOT NULL,
    "working_parent" TEXT NOT NULL CHECK ("working_parent" IN ('branch', 'commit')),
    "working_parent_branch_id" BLOB,
    "working_parent_commit_id" INTEGER,
    "files_matched_at" TEXT NOT NULL,
    "active_merge" TEXT NOT NULL,
    PRIMARY KEY ("workspace_id")
);
-- #[toasty::breakpoint]
CREATE TABLE IF NOT EXISTS "pending_files" (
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
);
-- #[toasty::breakpoint]
CREATE INDEX IF NOT EXISTS "index_pending_files_by_workspace_id" ON "pending_files" ("workspace_id");
