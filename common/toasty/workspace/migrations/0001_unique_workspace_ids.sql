-- Every workspace had the same ID, so each gets one of its own. No columns change.
UPDATE "workspaces" SET "workspace_id" = randomblob(16);
-- #[toasty::breakpoint]
UPDATE "pending_files" SET "workspace_id" = (SELECT "workspace_id" FROM "workspaces");
