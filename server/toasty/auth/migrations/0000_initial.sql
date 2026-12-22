CREATE TABLE IF NOT EXISTS "user_roles" (
    "user_id" BLOB NOT NULL,
    "role_id" BLOB NOT NULL,
    PRIMARY KEY ("user_id", "role_id")
);
-- #[toasty::breakpoint]
CREATE UNIQUE INDEX IF NOT EXISTS "index_user_roles_by_user_id" ON "user_roles" ("user_id");
-- #[toasty::breakpoint]
CREATE INDEX IF NOT EXISTS "index_user_roles_by_role_id" ON "user_roles" ("role_id");
-- #[toasty::breakpoint]
CREATE TABLE IF NOT EXISTS "sessions" (
    "id" BLOB NOT NULL,
    "user_id" BLOB NOT NULL,
    "created_at" TEXT NOT NULL,
    "updated_at" TEXT,
    "factor_id" BLOB,
    "aal" TEXT NOT NULL,
    "refreshed_at" TEXT,
    PRIMARY KEY ("id")
);
-- #[toasty::breakpoint]
CREATE TABLE IF NOT EXISTS "roles" (
    "id" BLOB NOT NULL,
    "name" TEXT NOT NULL,
    PRIMARY KEY ("id")
);
-- #[toasty::breakpoint]
CREATE INDEX IF NOT EXISTS "index_roles_by_name" ON "roles" ("name");
-- #[toasty::breakpoint]
CREATE TABLE IF NOT EXISTS "permissions" (
    "permission_type" TEXT NOT NULL CHECK ("permission_type" IN ('branch_list', 'branch_create', 'branch_edit', 'branch_edit_own', 'branch_delete', 'branch_delete_own', 'commit_list', 'commit_create', 'commit_edit', 'commit_edit_own', 'commit_delete', 'commit_delete_own', 'blob_download', 'merge_start', 'merge', 'lock_list', 'lock_create', 'lock_release', 'lock_release_own', 'lock_rule_list', 'lock_rule_edit', 'user_create', 'user_delete', 'user_reset_password', 'user_edit_role', 'user_list', 'permission_list', 'role_list', 'role_edit')),
    PRIMARY KEY ("permission_type")
);
-- #[toasty::breakpoint]
CREATE TABLE IF NOT EXISTS "role_permissions" (
    "role_id" BLOB NOT NULL,
    "permission_type" TEXT NOT NULL CHECK ("permission_type" IN ('branch_list', 'branch_create', 'branch_edit', 'branch_edit_own', 'branch_delete', 'branch_delete_own', 'commit_list', 'commit_create', 'commit_edit', 'commit_edit_own', 'commit_delete', 'commit_delete_own', 'blob_download', 'merge_start', 'merge', 'lock_list', 'lock_create', 'lock_release', 'lock_release_own', 'lock_rule_list', 'lock_rule_edit', 'user_create', 'user_delete', 'user_reset_password', 'user_edit_role', 'user_list', 'permission_list', 'role_list', 'role_edit')),
    PRIMARY KEY ("role_id", "permission_type")
);
-- #[toasty::breakpoint]
CREATE INDEX IF NOT EXISTS "index_role_permissions_by_role_id" ON "role_permissions" ("role_id");
-- #[toasty::breakpoint]
CREATE INDEX IF NOT EXISTS "index_role_permissions_by_permission_type" ON "role_permissions" ("permission_type");
-- #[toasty::breakpoint]
CREATE TABLE IF NOT EXISTS "refresh_tokens" (
    "id" BLOB NOT NULL,
    "token" TEXT NOT NULL,
    "user_id" BLOB NOT NULL,
    "session_id" BLOB NOT NULL,
    "created_at" TEXT NOT NULL,
    "expires_at" TEXT NOT NULL,
    "revoked_at" TEXT,
    PRIMARY KEY ("id")
);
-- #[toasty::breakpoint]
CREATE UNIQUE INDEX IF NOT EXISTS "index_refresh_tokens_by_token" ON "refresh_tokens" ("token");
-- #[toasty::breakpoint]
CREATE TABLE IF NOT EXISTS "invite_tokens" (
    "id" BLOB NOT NULL,
    "encrypted_token" TEXT NOT NULL,
    "user_id" BLOB NOT NULL,
    "created_at" TEXT NOT NULL,
    "expires_at" TEXT NOT NULL,
    PRIMARY KEY ("id")
);
-- #[toasty::breakpoint]
CREATE UNIQUE INDEX IF NOT EXISTS "index_invite_tokens_by_encrypted_token" ON "invite_tokens" ("encrypted_token");
-- #[toasty::breakpoint]
CREATE INDEX IF NOT EXISTS "index_invite_tokens_by_user_id" ON "invite_tokens" ("user_id");
-- #[toasty::breakpoint]
CREATE TABLE IF NOT EXISTS "users" (
    "id" BLOB NOT NULL,
    "aud" TEXT NOT NULL,
    "email" TEXT NOT NULL,
    "encrypted_password" TEXT NOT NULL,
    "confirmed_at" TEXT,
    "last_sign_in_at" TEXT,
    "created_at" TEXT NOT NULL,
    "updated_at" TEXT NOT NULL,
    PRIMARY KEY ("id")
);
-- #[toasty::breakpoint]
CREATE INDEX IF NOT EXISTS "index_users_by_email" ON "users" ("email");
-- #[toasty::breakpoint]
CREATE TABLE IF NOT EXISTS "password_reset_tokens" (
    "id" BLOB NOT NULL,
    "encrypted_token" TEXT NOT NULL,
    "user_id" BLOB NOT NULL,
    "created_at" TEXT NOT NULL,
    "expires_at" TEXT NOT NULL,
    PRIMARY KEY ("id")
);
-- #[toasty::breakpoint]
CREATE UNIQUE INDEX IF NOT EXISTS "index_password_reset_tokens_by_encrypted_token" ON "password_reset_tokens" ("encrypted_token");
-- #[toasty::breakpoint]
CREATE INDEX IF NOT EXISTS "index_password_reset_tokens_by_user_id" ON "password_reset_tokens" ("user_id");
