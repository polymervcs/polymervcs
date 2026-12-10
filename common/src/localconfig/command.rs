use aho_corasick::{AhoCorasick, MatchKind};

// Splits a custom diff or merge tool command into its program and arguments, the way programs on this platform read their own
// command line. On Windows a backslash is a directory separator, so `C:\Tools\merge.exe` stays as it is: backslashes are only
// special right before a quote, and an unclosed quote runs to the end. Elsewhere it's split like a POSIX shell would, so a
// backslash escapes the next character. Returns `None` if the command can't be parsed (only an unbalanced quote outside Windows).
pub(crate) fn split_command(command: &str) -> Option<Vec<String>> {
    #[cfg(windows)]
    {
        Some(winsplit::split(command))
    }
    #[cfg(not(windows))]
    {
        shlex::split(command)
    }
}

// Replaces each placeholder (`$OLD`, say) in the arguments with its value, reading each argument once from the start, so a
// value with a placeholder's name in it (a file named `$NEW.txt`) is passed as it is. Where one name starts another, the first
// given wins.
pub(crate) fn replace_placeholders(args: Vec<String>, placeholders: &[(&str, &str)]) -> Result<Vec<String>, anyhow::Error> {
    let (names, values): (Vec<&str>, Vec<&str>) = placeholders.iter().copied().unzip();
    let names = AhoCorasick::builder().match_kind(MatchKind::LeftmostFirst).build(names)?;
    Ok(args.into_iter().map(|arg| names.replace_all(&arg, &values)).collect())
}

#[cfg(test)]
#[path = "../../../test/common/unit/localconfig/command.rs"]
mod tests;
