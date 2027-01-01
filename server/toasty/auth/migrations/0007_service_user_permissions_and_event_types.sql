PRAGMA foreign_keys = OFF;
-- #[toasty::breakpoint]
CREATE TABLE "_toasty_new_permissions" (
    "permission_type" TEXT NOT NULL CHECK ("permission_type" IN ('branch_list', 'branch_create', 'branch_edit', 'branch_edit_own', 'branch_delete', 'branch_delete_own', 'commit_list', 'commit_create', 'commit_edit', 'commit_edit_own', 'commit_delete', 'commit_delete_own', 'blob_download', 'merge_start', 'merge', 'lock_list', 'lock_create', 'lock_release', 'lock_release_own', 'lock_rule_list', 'lock_rule_edit', 'user_create', 'user_delete', 'user_reset_password', 'user_edit_role', 'user_list', 'permission_list', 'role_list', 'role_edit', 'webhook_list', 'webhook_edit', 'service_user_edit', 'db_sync')),
    PRIMARY KEY ("permission_type")
);
-- #[toasty::breakpoint]
INSERT INTO "_toasty_new_permissions" ("permission_type") SELECT "permission_type" FROM "permissions";
-- #[toasty::breakpoint]
DROP TABLE "permissions";
-- #[toasty::breakpoint]
ALTER TABLE "_toasty_new_permissions" RENAME TO "permissions";
-- #[toasty::breakpoint]
PRAGMA foreign_keys = ON;
-- #[toasty::breakpoint]
PRAGMA foreign_keys = OFF;
-- #[toasty::breakpoint]
CREATE TABLE "_toasty_new_role_permissions" (
    "role_id" BLOB NOT NULL,
    "permission_type" TEXT NOT NULL CHECK ("permission_type" IN ('branch_list', 'branch_create', 'branch_edit', 'branch_edit_own', 'branch_delete', 'branch_delete_own', 'commit_list', 'commit_create', 'commit_edit', 'commit_edit_own', 'commit_delete', 'commit_delete_own', 'blob_download', 'merge_start', 'merge', 'lock_list', 'lock_create', 'lock_release', 'lock_release_own', 'lock_rule_list', 'lock_rule_edit', 'user_create', 'user_delete', 'user_reset_password', 'user_edit_role', 'user_list', 'permission_list', 'role_list', 'role_edit', 'webhook_list', 'webhook_edit', 'service_user_edit', 'db_sync')),
    PRIMARY KEY ("role_id", "permission_type")
);
-- #[toasty::breakpoint]
INSERT INTO "_toasty_new_role_permissions" ("role_id", "permission_type") SELECT "role_id", "permission_type" FROM "role_permissions";
-- #[toasty::breakpoint]
DROP TABLE "role_permissions";
-- #[toasty::breakpoint]
ALTER TABLE "_toasty_new_role_permissions" RENAME TO "role_permissions";
-- #[toasty::breakpoint]
PRAGMA foreign_keys = ON;
-- #[toasty::breakpoint]
PRAGMA foreign_keys = OFF;
-- #[toasty::breakpoint]
CREATE TABLE "_toasty_new_webhooks" (
    "id" BLOB NOT NULL,
    "name" TEXT NOT NULL,
    "url" TEXT NOT NULL,
    "event_types" TEXT NOT NULL,
    "branch_patterns" TEXT NOT NULL,
    "enabled" BOOLEAN NOT NULL,
    PRIMARY KEY ("id")
);
-- #[toasty::breakpoint]
INSERT INTO "_toasty_new_webhooks" ("id", "name", "url", "event_types", "branch_patterns", "enabled") SELECT "id", "name", "url", "event_types", "branch_patterns", "enabled" FROM "webhooks";
-- #[toasty::breakpoint]
DROP TABLE "webhooks";
-- #[toasty::breakpoint]
ALTER TABLE "_toasty_new_webhooks" RENAME TO "webhooks";
-- #[toasty::breakpoint]
PRAGMA foreign_keys = ON;
-- #[toasty::breakpoint]
CREATE INDEX "index_role_permissions_by_permission_type" ON "role_permissions" ("permission_type");
-- #[toasty::breakpoint]
CREATE INDEX "index_role_permissions_by_role_id" ON "role_permissions" ("role_id");
-- #[toasty::breakpoint]
CREATE UNIQUE INDEX "index_webhooks_by_name" ON "webhooks" ("name");
