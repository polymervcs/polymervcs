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
- `common/support/` is `common::testing`, the fixtures the tests share. It's library code (`common/src/lib.rs`
  includes it with a `#[path]`), compiled only for `common`'s own tests or with its `test-util` feature.
- A failing property test saves its seed in `<package>/proptest-regressions/`.

Normal builds don't read this folder: the modules above are only compiled for tests.
