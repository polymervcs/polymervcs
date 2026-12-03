use std::io::{BufRead, IsTerminal, Write};

pub struct SigninField {
    label: &'static str,
    /// `label` as it reads mid-sentence
    name: &'static str,
    env: &'static str,
    hidden: bool,
}

pub const SERVER_URL: SigninField = SigninField { label: "Server URL", name: "server URL", env: "PVCS_SERVER_URL", hidden: false };
pub const EMAIL: SigninField = SigninField { label: "Email", name: "email", env: "PVCS_EMAIL", hidden: false };
pub const PASSWORD: SigninField = SigninField { label: "Password", name: "password", env: "PVCS_PASSWORD", hidden: true };

/// Gets `field` from its environment variable, otherwise prompts for it when stdin is a terminal
/// (without echoing passwords), otherwise reads the next line of stdin, so the fields can be piped in.
/// `parse` checks the value, and a valid one from the environment variable is logged.
pub fn ask<T>(field: &SigninField, parse: impl FnOnce(String) -> Result<T, anyhow::Error>) -> Result<T, anyhow::Error> {
    let stdin = std::io::stdin();
    let is_terminal = stdin.is_terminal();
    let (value, from_env) = resolve(field, std::env::var(field.env).ok(), &mut stdin.lock(), is_terminal, |prompt| Ok(rpassword::prompt_password(prompt)?))?;
    // Never log passwords
    let shown = (!field.hidden).then(|| format!(" {value}")).unwrap_or_default();
    let parsed = parse(value)?;
    if from_env {
        tracing::info!("Using {}{shown} from {}", field.name, field.env);
    }
    Ok(parsed)
}

fn resolve(
    field: &SigninField,
    env_value: Option<String>,
    stdin: &mut impl BufRead,
    is_terminal: bool,
    read_hidden: impl FnOnce(&str) -> Result<String, anyhow::Error>,
) -> Result<(String, bool), anyhow::Error> {
    let prompt = format!("{}: ", field.label);
    // An empty variable is usually a CI secret that didn't expand, so it counts as unset
    let (value, from_env) = match env_value.filter(|value| !value.is_empty()) {
        Some(value) => (value, true),
        None if is_terminal && field.hidden => (read_hidden(&prompt)?, false),
        None => {
            if is_terminal {
                eprint!("{prompt}");
                std::io::stderr().flush()?;
            }
            (read_line(stdin)?.ok_or_else(|| no_value(field))?, false)
        },
    };

    let value = if field.hidden {
        // Only the line ending: spaces at either end may be part of a password
        let value = value.strip_suffix('\n').unwrap_or(&value);
        value.strip_suffix('\r').unwrap_or(value).to_owned()
    } else {
        value.trim().to_owned()
    };

    if value.is_empty() {
        return Err(anyhow::anyhow!("{} is empty", field.label));
    }
    Ok((value, from_env))
}

fn read_line(stdin: &mut impl BufRead) -> Result<Option<String>, anyhow::Error> {
    let mut line = String::new();
    Ok((stdin.read_line(&mut line)? > 0).then_some(line))
}

fn no_value(field: &SigninField) -> anyhow::Error {
    anyhow::anyhow!("No {} given: set {} or enter it when asked", field.name, field.env)
}

