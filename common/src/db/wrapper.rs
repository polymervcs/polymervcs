use std::sync::Arc;

pub struct DatabaseInner(pub native_db::Database<'static>);

pub type DatabaseWrapper = Arc<&'static DatabaseInner>;