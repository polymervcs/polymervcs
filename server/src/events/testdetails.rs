use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "type", content = "data")]
pub(crate) enum TestDetails {
    // With braces, so that receivers get an empty `data` rather than none
    Test {},
}
