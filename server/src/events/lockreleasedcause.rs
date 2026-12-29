use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub(crate) enum LockReleasedCause {
    Released,
    Removed,
    Committed,
}
