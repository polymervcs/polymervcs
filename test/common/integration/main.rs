//! `common`'s integration tests. They're all modules of this one test binary (the `[[test]]` target in
//! `common/Cargo.toml`), rather than one binary each, so that `common` and its dependencies are linked once instead of
//! once per file.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::string_slice,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::print_stdout,
    reason = "test code, where a panic is a failed test"
)]

#[cfg(feature = "keyring")]
mod home;
#[cfg(feature = "non-wasm")]
mod addchangedelete;
#[cfg(feature = "non-wasm")]
mod applymerge;
#[cfg(feature = "non-wasm")]
mod ancestry;
#[cfg(feature = "non-wasm")]
mod cancelmerge;
mod auth;
#[cfg(feature = "non-wasm")]
mod bearertoken;
mod blob;
#[cfg(feature = "non-wasm")]
mod branch;
#[cfg(feature = "non-wasm")]
mod branchdelete;
#[cfg(feature = "keyring")]
mod branchrequest;
#[cfg(feature = "non-wasm")]
mod branchparent;
mod commitchange;
mod credentials;
#[cfg(feature = "keyring")]
mod createworkspace;
mod commitpaths;
#[cfg(feature = "keyring")]
mod commitrequest;
#[cfg(feature = "non-wasm")]
mod commitdelete;
#[cfg(feature = "non-wasm")]
mod deletablecommits;
#[cfg(feature = "non-wasm")]
mod deletablecommitsdb;
#[cfg(feature = "non-wasm")]
mod diff;
#[cfg(feature = "keyring")]
mod editcommitrequest;
#[cfg(feature = "non-wasm")]
mod embeddedcolumns;
#[cfg(feature = "non-wasm")]
mod errors;
#[cfg(feature = "non-wasm")]
mod externaltools;
#[cfg(feature = "non-wasm")]
mod fileentries;
#[cfg(feature = "non-wasm")]
mod finddiffs;
#[cfg(feature = "non-wasm")]
mod findallentries;
#[cfg(feature = "non-wasm")]
mod findentries;
mod ids;
#[cfg(feature = "non-wasm")]
mod ignore;
#[cfg(feature = "non-wasm")]
mod localconfig;
mod lockrule;
#[cfg(feature = "non-wasm")]
mod lockrulematcher;
#[cfg(feature = "non-wasm")]
mod locks;
#[cfg(feature = "keyring")]
mod lockrequest;
#[cfg(feature = "non-wasm")]
mod merge;
#[cfg(feature = "non-wasm")]
mod mergedfile;
#[cfg(feature = "non-wasm")]
mod mergesamename;
#[cfg(feature = "keyring")]
mod mergetool;
// Names that aren't valid UTF-8: Linux allows any bytes, Windows any UTF-16 code units; macOS refuses them
#[cfg(all(feature = "non-wasm", any(target_os = "linux", windows)))]
mod nonutf8;
#[cfg(feature = "non-wasm")]
mod caseonly;
// Names no commit can have, which Linux and macOS allow on disk but Windows mostly refuses
#[cfg(all(feature = "non-wasm", unix))]
mod refusednames;
#[cfg(feature = "non-wasm")]
mod oracle;
#[cfg(feature = "non-wasm")]
mod mergedpending;
#[cfg(feature = "non-wasm")]
mod mergedrename;
#[cfg(feature = "non-wasm")]
mod mergedundo;
#[cfg(feature = "non-wasm")]
mod mergedignored;
#[cfg(feature = "non-wasm")]
mod namecollisions;
mod namekeys;
mod paths;
#[cfg(feature = "non-wasm")]
mod pendingfile;
#[cfg(feature = "non-wasm")]
mod pendingfiledb;
#[cfg(feature = "keyring")]
mod refresh;
#[cfg(feature = "non-wasm")]
mod refreshignored;
#[cfg(feature = "non-wasm")]
mod randomedits;
#[cfg(feature = "non-wasm")]
mod rebuildpending;
#[cfg(feature = "non-wasm")]
mod refreshpending;
#[cfg(feature = "non-wasm")]
mod renamefile;
mod renameworkspace;
#[cfg(feature = "keyring")]
mod requests;
#[cfg(feature = "non-wasm")]
mod resolveconflicts;
#[cfg(feature = "non-wasm")]
mod undo;
#[cfg(feature = "non-wasm")]
mod revision;
#[cfg(feature = "non-wasm")]
mod savedjson;
#[cfg(feature = "non-wasm")]
mod scale;
#[cfg(feature = "keyring")]
mod startmerge;
mod serverurl;
mod servicename;
#[cfg(feature = "non-wasm")]
mod sync;
mod testing;
#[cfg(feature = "non-wasm")]
mod toolcommands;
mod validation;
mod webhook;
#[cfg(feature = "non-wasm")]
mod wireformats;
#[cfg(feature = "non-wasm")]
mod workingparent;
#[cfg(feature = "non-wasm")]
mod workspacepaths;
