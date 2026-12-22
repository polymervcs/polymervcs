# Tests

Every package's tests live here, in a folder named after the package, rather than inside the package.

- `<package>/unit/` holds unit tests, which test private items. Each file mirrors the source file it tests (for
  example `common/unit/db/lockrulematcher.rs` tests `common/src/db/lockrulematcher.rs`), and that source file includes
  it as its `tests` module:

  ```rust
  #[cfg(test)]
  #[path = "../../../test/common/unit/db/lockrulematcher.rs"]
  mod tests;
  ```

  The file is the body of that module, so `use super::*;` reaches the source file's private items. Its path is
  relative to the folder of the source file that declares it.
- `common/integration/` is `common`'s integration test binary, the `[[test]]` target in `common/Cargo.toml`. Add a
  module to its `main.rs` rather than another `[[test]]` target, which would link all of `common` again.
- `server/e2e/` holds end-to-end tests: the real server, booted in the test's process on a free port of `127.0.0.1`
  with its data in a temporary folder, and the real client in `common` making workspaces from it, committing,
  branching, switching, merging and locking files, editing and deleting commits and branches, also as a second user
  with a role of their own, and the server's refusals. The server is a binary with no library, so `server/src/main.rs`
  includes the folder as a module of its own test binary, and they run with the server's unit tests. `harness.rs` has the `TestServer` fixture.
- `common/support/` is `common::testing`, the fixtures the tests share. It's library code (`common/src/lib.rs`
  includes it with a `#[path]`), compiled only for `common`'s own tests or with its `test-util` feature.
- The workspace denies clippy's panic lints (`unwrap_used`, `indexing_slicing`, `string_slice`, the lossy casts...,
  listed in the root `Cargo.toml`), but a panic in a test is a failed test, so test code may use them. The root
  `clippy.toml` allows the first four in `#[test]` functions and `#[cfg(test)]` modules; code outside those (the
  integration tests' helpers, `common::testing`, the end-to-end tests) gets an `#![allow(...)]` at the top of its
  folder's root file (`common/integration/main.rs`, `common/support/mod.rs`, `server/e2e/mod.rs`). Copy it into a new
  test folder's root, or into a unit test file that needs more than those four. `unsafe` is forbidden, in tests too.
- A failing property test saves its seed in `<package>/proptest-regressions/`.
- `common/fuzz/` holds fuzz targets for what `common` reads from clients, servers and people: blob download frames
  (`blob_frames`), commit frames as the server decodes them (`commit_frame`), lock rule patterns (`lock_rule_pattern`)
  and server addresses (`server_url`). It's a cargo-fuzz project and a workspace of its own, so normal builds and CI
  never build it. A crash it finds becomes a regular test in `common/integration/` or `common/unit/`.

  It needs cargo-fuzz (`cargo binstall cargo-fuzz`). Build with the stable compiler and `RUSTC_BOOTSTRAP=1` rather
  than nightly: the database driver's `branches` dependency (0.4) doesn't compile on current nightly. Name the target,
  since the prebuilt cargo-fuzz defaults to musl, which sanitizers can't use, and pass `reqwest_unstable`, as setting
  `RUSTFLAGS` makes cargo skip `.cargo/config.toml`'s flags. From `test/common/fuzz/`:

  ```sh
  export RUSTC_BOOTSTRAP=1 RUSTFLAGS="--cfg reqwest_unstable"
  cargo +stable fuzz build --fuzz-dir . --target x86_64-unknown-linux-gnu
  cargo +stable fuzz run --fuzz-dir . --target x86_64-unknown-linux-gnu server_url -- -max_total_time=600
  ```

  Start `commit_frame` from frames that decode, and give it the names its CBOR uses:

  ```sh
  cargo +stable run --example commit_frame_seeds -- corpus/commit_frame
  cargo +stable fuzz run --fuzz-dir . --target x86_64-unknown-linux-gnu commit_frame -- -dict=commit_frame.dict
  ```

  `corpus/` and `artifacts/` (inputs that failed) are left out of git.

## Database migrations

The client and server apply a database's new migrations when they open it. Each database has its own, built into the
programs: the repository's (`common/toasty/db/`, the same on the client and the server), the workspace's
(`common/toasty/workspace/`) and the server's auth database's (`server/toasty/auth/`).

After changing a model or an enum stored in columns, the `migrations_match_the_models` tests fail until there's a
migration with the change. The same tests write it:

```sh
NEW_MIGRATION=add_branch_colour cargo nextest run -p common -p server --no-default-features \
  --features common/desktop,common/server,server/server --no-capture -E 'test(migrations_match_the_models)'
```

This adds a file to the database's `migrations/` and `snapshots/` folders, and to its `history.toml`. Read the SQL before
keeping it, and edit it if needed:

- A renamed table or column is written as a drop and an add, which loses its data. Change it to a rename.
- A new column that isn't optional has no value for the rows already there. Give it a default, or fill it in.

Never change a migration that's been released, as databases that have it won't apply it again. The `toasty` command-line
tool can't be used here: it puts every model in a program into one database. The first migrations have `IF NOT EXISTS`
added by hand, so that databases made by version 0.1.0, which had no migrations, can apply them.

## Coverage, mutation testing

To measure coverage, install cargo-llvm-cov (`cargo binstall cargo-llvm-cov`, then
`rustup component add llvm-tools-preview`) and run the tests through it from the repository root. Leave this folder
out of the report: the unit test files are compiled into their packages through `#[path]`, so they'd count as
package code.

```sh
cargo llvm-cov nextest --no-report -p common --features desktop,server
cargo llvm-cov nextest --no-report -p server --no-default-features --features server
cargo llvm-cov report --html --ignore-filename-regex '/test/'
```

The report is in `target/llvm-cov/html/`. Doc tests aren't counted: that needs a nightly compiler.

To find code the tests don't check, install cargo-mutants (`cargo binstall cargo-mutants`) and run it from the
repository root on the files you're looking at, with the tests that cover them, since running every test for every
mutant takes hours:

```sh
RUSTFLAGS="--cfg reqwest_unstable" cargo mutants -p common --features desktop,server --test-tool nextest \
  --cap-lints true --gitignore true -j 3 -f common/src/db/lockrule.rs -- -E 'test(/^lockrule::/)'
```

A mutant the filtered tests miss may still be caught by others: run the missed ones again (`-F` with a part of their
names) with `-E 'not test(/::deep::/) and not test(/randomedits|scale::/)'`, which leaves out only the slowest tests.
`--cap-lints true` is needed because the workspace denies unused variables, which many mutants leave; it sets
`RUSTFLAGS`, which makes cargo skip `.cargo/config.toml`'s flags, so they're given again. `--gitignore true` keeps
build folders (the fuzz project's is over 10 GB) out of the copies it builds in. Each job builds in its own copy with
its own `target`, under `TMPDIR`: three jobs can fill a small `/tmp`, so point `TMPDIR` at a folder with room.
Results are in `mutants.out/` (`missed.txt`, `caught.txt`...).

Normal builds don't read this folder: the modules above are only compiled for tests.
