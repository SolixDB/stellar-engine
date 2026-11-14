use thiserror::Error;

#[derive(Debug, Error)]
pub enum Error {
    #[error("http request failed: {0}")]
    Http(#[from] reqwest::Error),

    #[error("object not found in data lake: {key}")]
    NotFound { key: String },

    #[error("zstd decompression failed: {0}")]
    Decompress(#[source] std::io::Error),

    #[error("xdr decode failed: {0}")]
    Xdr(#[from] stellar_xdr::Error),

    #[error("failed to parse data lake config: {0}")]
    ConfigParse(#[from] serde_json::Error),

    #[error("invalid data lake config: {0}")]
    InvalidConfig(String),

    #[error("{key} holds ledgers {got:?}, expected {expected:?}")]
    UnexpectedBatch {
        key: String,
        expected: (u32, u32),
        got: (u32, u32),
    },

    #[error("decode task failed: {0}")]
    Task(#[from] tokio::task::JoinError),
}

pub type Result<T, E = Error> = std::result::Result<T, E>;
