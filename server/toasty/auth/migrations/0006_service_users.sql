CREATE TABLE "service_tokens" (
    "id" BLOB NOT NULL,
    "service_user_id" BLOB NOT NULL,
    "name" TEXT NOT NULL,
    "encrypted_token" TEXT NOT NULL,
    "created_at" TEXT NOT NULL,
    "expires_at" TEXT,
    "last_used_at" TEXT,
    PRIMARY KEY ("id")
);
-- #[toasty::breakpoint]
CREATE INDEX "index_service_tokens_by_service_user_id" ON "service_tokens" ("service_user_id");
-- #[toasty::breakpoint]
CREATE UNIQUE INDEX "index_service_tokens_by_encrypted_token" ON "service_tokens" ("encrypted_token");
-- #[toasty::breakpoint]
CREATE TABLE "service_users" (
    "id" BLOB NOT NULL,
    "name" TEXT NOT NULL,
    "role_id" BLOB NOT NULL,
    "created_at" TEXT NOT NULL,
    PRIMARY KEY ("id")
);
-- #[toasty::breakpoint]
CREATE UNIQUE INDEX "index_service_users_by_name" ON "service_users" ("name");
-- #[toasty::breakpoint]
CREATE INDEX "index_service_users_by_role_id" ON "service_users" ("role_id");
