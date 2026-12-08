//! `common`'s integration tests. They're all modules of this one test binary, rather than one binary per file in
//! `common/tests/`, so that `common` and its dependencies are linked once instead of once per file.

#[cfg(feature = "keyring")]
mod home;
#[cfg(feature = "non-wasm")]
mod blob;
mod commitchange;
#[cfg(feature = "non-wasm")]
mod ignore;
mod paths;
#[cfg(feature = "keyring")]
mod refresh;
mod serverurl;
#[cfg(feature = "non-wasm")]
mod sync;
mod testing;
