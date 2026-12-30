use std::fmt;

use nutype::nutype;

#[nutype(
    sanitize(trim),
    validate(with = check, error = ServiceNameError),
    derive(Debug, Clone, PartialEq, Eq, Hash, AsRef, Display, TryFrom, Into, Serialize, Deserialize),
    derive_unchecked(toasty::Embed),
)]
pub struct ServiceName(String);

impl ServiceName {
    #[must_use]
    pub fn as_str(&self) -> &str {
        self.as_ref()
    }
}

/// Why a name isn't one `ServiceName::try_new` accepts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServiceNameError(&'static str);

impl fmt::Display for ServiceNameError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.0)
    }
}

impl std::error::Error for ServiceNameError {}

fn check(name: &str) -> Result<(), ServiceNameError> {
    if name.is_empty() {
        return Err(ServiceNameError("Enter a name"));
    }
    if name.chars().any(char::is_control) {
        return Err(ServiceNameError("Names can't contain tabs or line breaks"));
    }
    if name.contains('@') {
        return Err(ServiceNameError("Names can't contain @, so they aren't taken for an email address"));
    }
    Ok(())
}
