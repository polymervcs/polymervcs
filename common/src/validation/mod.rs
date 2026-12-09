//! Checks on names that come from other users, before they're written to disk.
//!
//! Adapted from the `path` module of `gix-validate` 0.13.2 (<https://github.com/GitoxideLabs/gitoxide>, by Sebastian
//! Thiel and the gitoxide contributors), used under the MIT license in `LICENSE-MIT` in this folder; the crate is
//! licensed MIT OR Apache-2.0. Its `reference`, `tag` and `submodule` modules check Git names PolymerVCS doesn't
//! have, so they weren't copied.

pub mod path;
