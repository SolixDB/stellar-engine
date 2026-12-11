use std::path::PathBuf;

use thiserror::Error;

#[derive(Debug, Error)]
pub enum Error {
    #[error("http request failed")]
    Http(#[from] reqwest::Error),

    #[error("object not found in data lake: {key}")]
    NotFound { key: String },

    #[error("zstd decompression failed")]
    Decompress(#[source] std::io::Error),

    #[error("xdr decode failed")]
    Xdr(#[from] stellar_xdr::Error),

    #[error("failed to parse data lake config")]
    ConfigParse(#[from] serde_json::Error),

    #[error("invalid data lake config: {0}")]
    InvalidConfig(String),

    #[error("data lake is for {got:?}, expected {expected:?}")]
    WrongNetwork { expected: String, got: String },

    #[error("{key} holds ledgers {got:?}, expected {expected:?}")]
    UnexpectedBatch {
        key: String,
        expected: (u32, u32),
        got: (u32, u32),
    },

    #[error("ledger {ledger} has a result for transaction {hash} but no envelope")]
    MissingEnvelope { ledger: u32, hash: String },

    #[error("failed to serialize to json")]
    Serialize(#[source] serde_json::Error),

    #[error("failed to read checkpoint {path:?}")]
    CheckpointRead {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },

    #[error("failed to write checkpoint {path:?}")]
    CheckpointWrite {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },

    #[error("checkpoint {path:?} holds {contents:?}, expected a ledger number")]
    InvalidCheckpoint { path: PathBuf, contents: String },

    #[error("clickhouse request failed")]
    ClickHouse(#[from] clickhouse::error::Error),

    #[error("decode task failed")]
    Task(#[from] tokio::task::JoinError),
}

pub type Result<T, E = Error> = std::result::Result<T, E>;
