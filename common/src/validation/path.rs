//! Whether a name can be part of a path in a commit, which every client writes under its workspace folder.
//!
//! Adapted from `gix-validate`'s `path` module (see `mod.rs`). Changes from it:
//! - It protects the workspace's `.pvcs` folder instead of Git's `.git`, and has no `.gitmodules` checks, as
//!   commits have no symbolic links or submodules.
//! - Every protection is always on, whatever system runs it: a commit made on one system is written on all of them.
//!   So there's no `Options`, and no `Mode`.
//! - Names are `&str`, as paths are `String`s throughout PolymerVCS.
//! - `.pvcs` is matched in any case by Unicode's rules, not only ASCII's, so `.pvcſ` (a long s) is `.pvcs` too, as
//!   file systems that fold case by Unicode's rules read it. Windows short names `PVCS~<n>` are refused for any `n`,
//!   not only `1`.
//! - The messages are written to follow the name they're about.

pub mod component {
    /// Why [`component()`](super::component()) refused a name. Its message follows the name, as in
    /// `format!("{name:?} {err}")`.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum Error {
        Empty,
        PathSeparator,
        WindowsPathPrefix,
        WindowsReservedName,
        WindowsIllegalCharacter,
        DotPvcsDir,
        Relative,
    }

    impl std::fmt::Display for Error {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            match self {
                Error::Empty => write!(f, "is empty: a path can't start or end with `/`, or have two together"),
                Error::PathSeparator => write!(f, r"has a `/` or `\`, which separate folders"),
                Error::WindowsPathPrefix => write!(f, "starts with a drive on Windows"),
                Error::WindowsReservedName => write!(f, "is a device on Windows"),
                Error::WindowsIllegalCharacter => write!(
                    f,
                    r#"can't be written on Windows, which refuses names ending in a dot or space, or with control characters or any of <>:"|?*"#
                ),
                Error::DotPvcsDir => write!(f, "names the workspace's `.pvcs` folder on some systems"),
                Error::Relative => write!(f, "names the folder it's in, or the one above it"),
            }
        }
    }

    impl std::error::Error for Error {}
}

/// Checks that `input` can be one name in a path in a commit: on no system can it lead out of the folder it's written
/// in, name the workspace's `.pvcs` folder, or fail to be written.
pub fn component(input: &str) -> Result<&str, component::Error> {
    if input.is_empty() {
        return Err(component::Error::Empty);
    }
    if input == ".." || input == "." {
        return Err(component::Error::Relative);
    }
    if input.contains(['/', '\\']) {
        return Err(component::Error::PathSeparator);
    }
    if input.chars().nth(1) == Some(':') {
        return Err(component::Error::WindowsPathPrefix);
    }
    if is_dot_hfs(input, ".PVCS") {
        return Err(component::Error::DotPvcsDir);
    }
    if is_dot_pvcs_ntfs(input) {
        return Err(component::Error::DotPvcsDir);
    }
    if let Some(err) = check_win_devices_and_illegal_characters(input) {
        return Err(err);
    }
    Ok(input)
}

/// Return `true` if the path component at `input` looks like a Windows device, like `CON`
/// or `LPT1` (case-insensitively).
///
/// This is relevant only on Windows, where one may be tricked into reading or writing to such devices.
/// When reading from `CON`, a console-program may block until the user provided input.
pub fn component_is_windows_device(input: &str) -> bool {
    is_win_device(input.as_bytes())
}

fn is_win_device(input: &[u8]) -> bool {
    let Some(in3) = input.get(..3) else { return false };
    if in3.eq_ignore_ascii_case(b"AUX") && is_done_windows(input.get(3..)) {
        return true;
    }
    if in3.eq_ignore_ascii_case(b"NUL") && is_done_windows(input.get(3..)) {
        return true;
    }
    if in3.eq_ignore_ascii_case(b"PRN") && is_done_windows(input.get(3..)) {
        return true;
    }
    // Note that the following allows `COM0`, even though `LPT0` is not allowed.
    // Even though tests seem to indicate that neither `LPT0` nor `COM0` are valid
    // device names, it's unclear this truly is the case in all possible versions and editions
    // of Windows.
    // Hence, justification for this asymmetry is merely to do exactly the same as Git does,
    // and to have exactly the same behaviour during validation (for worktree-writes).
    if in3.eq_ignore_ascii_case(b"COM")
        && input.get(3).is_some_and(|n| *n >= b'1' && *n <= b'9')
        && is_done_windows(input.get(4..))
    {
        return true;
    }
    if in3.eq_ignore_ascii_case(b"LPT")
        && input.get(3).is_some_and(u8::is_ascii_digit)
        && is_done_windows(input.get(4..))
    {
        return true;
    }
    if in3.eq_ignore_ascii_case(b"CON")
        && (is_done_windows(input.get(3..))
            || (input.get(3..6).is_some_and(|n| n.eq_ignore_ascii_case(b"IN$")) && is_done_windows(input.get(6..)))
            || (input.get(3..7).is_some_and(|n| n.eq_ignore_ascii_case(b"OUT$")) && is_done_windows(input.get(7..))))
    {
        return true;
    }
    false
}

fn check_win_devices_and_illegal_characters(input: &str) -> Option<component::Error> {
    let input = input.as_bytes();
    if is_win_device(input) {
        return Some(component::Error::WindowsReservedName);
    }
    if input.iter().any(|b| *b < 0x20 || b":<>\"|?*".contains(b)) {
        return Some(component::Error::WindowsIllegalCharacter);
    }
    if input.ends_with(b".") || input.ends_with(b" ") {
        return Some(component::Error::WindowsIllegalCharacter);
    }
    None
}

/// Whether HFS+ reads `input` as `name`, which is given in upper case.
fn is_dot_hfs(input: &str, name: &str) -> bool {
    let input = input.chars().filter(|c| match *c as u32 {
        // Case-insensitive HFS+ skips these code points as "ignorable" when comparing filenames. See:
        // https://github.com/git/git/commit/6162a1d323d24fd8cbbb1a6145a91fb849b2568f
        // https://developer.apple.com/library/archive/technotes/tn/tn1150.html#StringComparisonAlgorithm
        // https://github.com/apple-oss-distributions/hfs/blob/main/core/UCStringCompareData.h
            0x200c | // ZERO WIDTH NON-JOINER
            0x200d | // ZERO WIDTH JOINER
            0x200e | // LEFT-TO-RIGHT MARK
            0x200f | // RIGHT-TO-LEFT MARK
            0x202a | // LEFT-TO-RIGHT EMBEDDING
            0x202b | // RIGHT-TO-LEFT EMBEDDING
            0x202c | // POP DIRECTIONAL FORMATTING
            0x202d | // LEFT-TO-RIGHT OVERRIDE
            0x202e | // RIGHT-TO-LEFT OVERRIDE
            0x206a | // INHIBIT SYMMETRIC SWAPPING
            0x206b | // ACTIVATE SYMMETRIC SWAPPING
            0x206c | // INHIBIT ARABIC FORM SHAPING
            0x206d | // ACTIVATE ARABIC FORM SHAPING
            0x206e | // NATIONAL DIGIT SHAPES
            0x206f | // NOMINAL DIGIT SHAPES
            0xfeff => false, // ZERO WIDTH NO-BREAK SPACE
            _ => true
        });
    input.flat_map(char::to_uppercase).eq(name.chars())
}

/// Whether NTFS reads `input` as `.pvcs`: its name in any case, or its short name `PVCS~<n>`, followed by nothing
/// but dots and spaces (which Windows drops), up to the end or a `:` (which starts a data stream).
fn is_dot_pvcs_ntfs(input: &str) -> bool {
    if let Some(rest) = strip_prefix_ignoring_case(input, ".PVCS") {
        return is_done_ntfs(Some(rest.as_bytes()));
    }
    if let Some(rest) = strip_prefix_ignoring_case(input, "PVCS~") {
        let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
        return digits > 0 && is_done_ntfs(rest.as_bytes().get(digits..));
    }
    false
}

/// What follows the start of `input` that reads as `prefix` (in upper case) in any case, by Unicode's rules.
fn strip_prefix_ignoring_case<'a>(input: &'a str, prefix: &str) -> Option<&'a str> {
    let mut prefix = prefix.chars().peekable();
    for (i, c) in input.char_indices() {
        if prefix.peek().is_none() {
            return Some(&input[i..]);
        }
        for upper in c.to_uppercase() {
            if prefix.next() != Some(upper) {
                return None;
            }
        }
    }
    prefix.peek().is_none().then_some("")
}

/// Check if trailing filename bytes leave a match to special files like `.pvcs` unchanged in NTFS.
fn is_done_ntfs(input: Option<&[u8]>) -> bool {
    // Skip spaces and dots. Then return true if we are at the end or a colon.
    let Some(input) = input else { return true };
    for b in input {
        if *b == b':' {
            return true;
        }
        if *b != b' ' && *b != b'.' {
            return false;
        }
    }
    true
}

/// Check if trailing filename bytes leave a match to Windows reserved device names unchanged.
fn is_done_windows(input: Option<&[u8]>) -> bool {
    // Skip spaces. Then return true if we are at the end or a dot or colon.
    let Some(input) = input else { return true };
    let skip = input.iter().take_while(|b| **b == b' ').count();
    let Some(next) = input.get(skip) else { return true };
    *next == b'.' || *next == b':'
}
