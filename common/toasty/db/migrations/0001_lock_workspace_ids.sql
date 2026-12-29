-- Names didn't tell workspaces apart, so which one took a lock that's already there isn't known: it gets the nil ID, which
-- no workspace has.
ALTER TABLE "locks" DROP COLUMN "workspace_name";
-- #[toasty::breakpoint]
ALTER TABLE "locks" ADD COLUMN "workspace_id" BLOB NOT NULL DEFAULT x'00000000000000000000000000000000';
