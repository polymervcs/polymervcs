#[derive(Debug, Clone)]
pub enum IPC {
    Connected,
    Disconnected,
}

#[derive(Debug, Clone)]
pub enum VCGUIMessage {
    IPC(IPC),
    WorkspaceName(String),
}