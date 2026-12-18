# PolymerVCS

PolymerVCS is a version control system for game development, and other projects with text and binary files.

It includes the self-hostable server, command line client, and desktop GUI client, all of which work on Linux, MacOS, and Windows.

[Website](https://polymervcs.com) · [Documentation](https://polymervcs.com/docs/) · [Downloads](https://polymervcs.com/downloads) · [Source code](https://github.com/polymervcs/polymervcs) · [Issues](https://github.com/polymervcs/polymervcs/issues)

> [!WARNING]
> PolymerVCS is in alpha. Expect bugs, feature changes, and irrecoverable data loss.
> **Do not use it for production workloads**, for now.

## Building from source

You need:

- Stable [Rust](https://rustup.rs), with the WebAssembly target for the server's web UI: `rustup target add wasm32-unknown-unknown`
- The [Dioxus](https://dioxuslabs.com) CLI, in the same version as the `dioxus` crate: `cargo binstall dioxus-cli@0.7.10`
- On Linux, a C compiler, `pkg-config` and WebKitGTK 4.1. On Debian and Ubuntu: `sudo apt install build-essential pkg-config libwebkit2gtk-4.1-dev`

Run these from the top of the repository:

| | Run while developing | Build for release |
| --- | --- | --- |
| Desktop app | `dx serve --package gui` | `dx build --release --package gui` |
| Server | `dx serve --package server` | `dx bundle --web --release --package server --out-dir dist/server` |
| Command line | `cargo run -p cmd -- --help` | `cargo build --release -p cmd` |

A server you run yourself keeps its data in `.pvcs-server` in your home folder.

The compiled CSS is checked in, so you only need Node.js to change the styling. Run `npm install` once, then keep `./tailwind-gui.sh` or `./tailwind-server.sh` running while you work.

### Tests

`packaging/test.sh` runs Clippy and every test, as CI does. It needs [cargo-nextest](https://nexte.st): `cargo binstall cargo-nextest`. [test/README.md](https://github.com/polymervcs/polymervcs/blob/master/test/README.md) explains how the tests are organised, and how to run the fuzz targets, coverage and mutation testing.

## [AI Disclosure](https://polymervcs.com/docs/misc/ai-disclosure.html)
