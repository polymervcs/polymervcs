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
CREATE UNIQUE INDEX "index_webhooks_by_name" ON "webhooks" ("name");
