use std::path::PathBuf;

#[derive(Debug, thiserror::Error)]
pub enum ContractError {
    #[error("I/O error on {path}: {source}")]
    Io { path: PathBuf, source: std::io::Error },
    #[error("invalid TOML in {path}: {message}")]
    Toml { path: PathBuf, message: String },
    #[error("invalid manifest: {0}")]
    InvalidManifest(String),
    #[error("package requires contract {required}, but this runtime provides {provided}")]
    Incompatible { required: String, provided: String },
    #[error("the launcher uses contract {launcher}, but this game was built for contract {game}")]
    LaunchMismatch { launcher: String, game: String },
    #[error("invalid launch context: {0}")]
    InvalidLaunch(String),
    #[error("could not determine the user's home/config directories")]
    NoHomeDir,
}

impl ContractError {
    pub(crate) fn io(path: impl Into<PathBuf>, source: std::io::Error) -> Self {
        Self::Io { path: path.into(), source }
    }
}
