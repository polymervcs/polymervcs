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

#[cfg(test)]
#[path = "../../../test/common/unit/localconfig/command.rs"]
mod tests;
