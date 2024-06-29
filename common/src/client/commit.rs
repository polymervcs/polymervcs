use axum_typed_multipart::{FieldData, TryFromMultipart};
use tempfile::NamedTempFile;

#[derive(Debug, TryFromMultipart)]
pub struct CommitArgs {
    pub message: String,
    pub blobs: FieldData<NamedTempFile>
}
