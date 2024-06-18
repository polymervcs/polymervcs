use thiserror::Error;

#[derive(Debug, Error)]
pub enum Error {
    #[error("DBError")]
    DBError(#[from] native_db::db_type::Error),
    #[error("IOError")]
    IOError(#[from] std::io::Error),
    #[error("NotifyError")]
    NotifyError(#[from] notify::Error),
    #[error("RecvError")]
    RecvError(#[from] remoc::rch::base::RecvError),
    #[error("TomlDeError")]
    TomlDeError(#[from] toml::de::Error),
}