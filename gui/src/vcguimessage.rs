#[derive(Debug, Clone)]
pub enum VCGUIMessage {
    WorkspaceName(String),
    WorkspaceUpdated,
}