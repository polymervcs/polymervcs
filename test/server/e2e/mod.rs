//! End-to-end tests: the real server, booted in this process, and the real client in `common`, with nothing mocked in
//! between. Each test starts a [`TestServer`](harness::TestServer), makes workspaces from it as a person would, and
//! checks what reaches the other workspaces and the server.
//!
//! They're compiled into the server's own test binary (`server/src/main.rs` includes this folder), as the server is a
//! binary with no library another test crate could link. Like the server's unit tests, they run with
//! `cargo nextest run -p server --no-default-features --features server`, which runs each test in its own process, as
//! the client's session store and HTTP client are set once per process.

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

mod accessdenied;
mod authevents;
mod branches;
mod edits;
mod commitfiles;
mod events;
mod eventstream;
mod harness;
mod locks;
mod merges;
mod permissions;
mod servicetokens;
mod sync;
mod webhooks;
