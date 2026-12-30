use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub(crate) enum UserPasswordResetCause {
    Forced,
    LinkUsed,
}
