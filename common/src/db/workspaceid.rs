use crate::db::uuidid::uuid_id;

uuid_id! {
    /// A workspace's ID, made with it, which its locks on the server have too: no two workspaces share one, whatever
    /// they're named.
    #[derive(Default)]
    pub struct WorkspaceId(pub Uuid);
}
